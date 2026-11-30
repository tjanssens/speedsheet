//! Optional GitHub login for the feedback dialog. With it, feedback becomes a GitHub issue under
//! the user's own account, without leaving the app. It uses GitHub's device flow: the app shows a
//! short code, the user enters it on github.com once, and the app receives a token. Only the
//! client id of the "SpeedSheet Feedback" GitHub App is needed, which is public; no secret ships
//! with the app. Without a login, feedback goes the old way (feedback proxy or a prefilled page).
//!
//! Everything here is plain HTTP against `Endpoints`, so tests point it at a local server.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Client id of the "SpeedSheet Feedback" GitHub App (public, not a secret). Empty means
/// the login is not offered. A build can override it with `SPEEDSHEET_GITHUB_CLIENT_ID`.
const CLIENT_ID: &str = "Iv23li7tuJTJmoRtNnFm";

pub fn client_id() -> Option<&'static str> {
    option_env!("SPEEDSHEET_GITHUB_CLIENT_ID").filter(|s| !s.is_empty()).or(Some(CLIENT_ID).filter(|s| !s.is_empty()))
}

/// Where GitHub lives: the website (login) and the REST API.
#[derive(Clone)]
pub struct Endpoints {
    pub web: String,
    pub api: String,
}

impl Endpoints {
    pub fn github() -> Self {
        Endpoints { web: "https://github.com".into(), api: "https://api.github.com".into() }
    }
}

type Res<T> = Result<T, String>;

const USER_AGENT: &str = "SpeedSheet";

/// What the user needs to log in: the code to type at `verification_uri`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// Ask GitHub for a login code. `public_repo` matters only for an OAuth App; a GitHub App gets
/// the permissions it was created with (Issues: read and write) and ignores the scope.
pub fn start(ep: &Endpoints, client_id: &str) -> Res<DeviceCode> {
    let v: serde_json::Value = ureq::post(format!("{}/login/device/code", ep.web))
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .send_form([("client_id", client_id), ("scope", "public_repo")])
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if let Some(error) = v["error"].as_str() {
        return Err(describe_error(error, &v));
    }
    serde_json::from_value(v).map_err(|e| format!("unexpected answer from GitHub: {e}"))
}

/// One answer while waiting for the user to approve.
#[derive(Debug, PartialEq)]
pub enum Poll {
    Token(String),
    Pending,
    /// Poll less often: GitHub sends the new interval.
    SlowDown(Option<u64>),
}

pub fn poll_once(ep: &Endpoints, client_id: &str, device_code: &str) -> Res<Poll> {
    let v: serde_json::Value = ureq::post(format!("{}/login/oauth/access_token", ep.web))
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .send_form([
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if let Some(token) = v["access_token"].as_str().filter(|t| !t.is_empty()) {
        return Ok(Poll::Token(token.to_string()));
    }
    match v["error"].as_str() {
        Some("authorization_pending") => Ok(Poll::Pending),
        Some("slow_down") => Ok(Poll::SlowDown(v["interval"].as_u64())),
        Some(error) => Err(describe_error(error, &v)),
        None => Err("unexpected answer from GitHub".into()),
    }
}

fn describe_error(error: &str, v: &serde_json::Value) -> String {
    match error {
        "expired_token" => "the code expired; start the login again".into(),
        "access_denied" => "the login was cancelled on GitHub".into(),
        "device_flow_disabled" => "GitHub login is not enabled for this app".into(),
        _ => v["error_description"].as_str().unwrap_or(error).to_string(),
    }
}

/// Wait until the user approved the code (or it expired, was denied, or `cancelled` says stop).
/// `sleep` is injected so tests don't wait; time is counted from the sleeps, not the clock.
pub fn wait_for_token(
    ep: &Endpoints,
    client_id: &str,
    code: &DeviceCode,
    cancelled: &dyn Fn() -> bool,
    sleep: &dyn Fn(Duration),
) -> Res<String> {
    let mut interval = code.interval.max(1);
    let mut waited = 0;
    loop {
        if waited >= code.expires_in {
            return Err("the code expired; start the login again".into());
        }
        sleep(Duration::from_secs(interval));
        waited += interval;
        if cancelled() {
            return Err("login cancelled".into());
        }
        match poll_once(ep, client_id, &code.device_code)? {
            Poll::Token(token) => return Ok(token),
            Poll::Pending => {}
            Poll::SlowDown(new) => interval = new.unwrap_or(interval + 5).max(interval + 1),
        }
    }
}

/// Why a call with a token failed.
#[derive(Debug, PartialEq)]
pub enum ApiError {
    /// The token is no longer valid (revoked or expired): log in again.
    Unauthorized,
    Other(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unauthorized => write!(f, "your GitHub login has expired; log in again"),
            ApiError::Other(e) => write!(f, "{e}"),
        }
    }
}

fn api_error(e: ureq::Error) -> ApiError {
    match e {
        ureq::Error::StatusCode(401) => ApiError::Unauthorized,
        ureq::Error::StatusCode(code) => ApiError::Other(format!("GitHub answered with status {code}")),
        e => ApiError::Other(format!("could not reach GitHub: {e}")),
    }
}

/// The GitHub login name the token belongs to.
pub fn user_login(ep: &Endpoints, token: &str) -> Result<String, ApiError> {
    let v: serde_json::Value = ureq::get(format!("{}/user", ep.api))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(api_error)?
        .body_mut()
        .read_json()
        .map_err(|e| ApiError::Other(e.to_string()))?;
    v["login"].as_str().map(str::to_string).ok_or_else(|| ApiError::Other("GitHub did not say who you are".into()))
}

/// What the feedback dialog sends, plus the app details added to every report.
pub struct Report<'a> {
    pub message: &'a str,
    pub version: &'a str,
    pub os: &'a str,
    pub os_version: &'a str,
    pub arch: &'a str,
}

const MAX_MESSAGE: usize = 10_000;

/// Issue title and body, in the same shape the feedback proxy uses, so the feedback task finds
/// both (`<!-- speedsheet-feedback -->`).
pub fn issue_text(r: &Report) -> (String, String) {
    let message: String = r.message.trim().chars().take(MAX_MESSAGE).collect();
    let first_line: String = message.lines().next().unwrap_or_default().chars().take(80).collect();
    let title = if first_line.trim().is_empty() { "Feedback".to_string() } else { format!("Feedback: {}", first_line.trim()) };
    let or_unknown = |s: &str| if s.trim().is_empty() { "unknown".to_string() } else { s.trim().to_string() };
    let body = format!(
        "{message}\n\n---\n**App version:** {}\n**OS:** {} {} ({})\n\n_Sent from the in-app feedback button._\n<!-- speedsheet-feedback -->",
        or_unknown(r.version),
        or_unknown(r.os),
        r.os_version.trim(),
        if r.arch.trim().is_empty() { "?" } else { r.arch.trim() },
    );
    (title, body)
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub issue_url: String,
    pub number: u64,
}

/// File the issue as the logged-in user. The `feedback` label sticks only for people with push
/// access (GitHub drops it silently for others); when the label does not exist, file without it.
pub fn create_issue(ep: &Endpoints, repo: &str, token: &str, title: &str, body: &str) -> Result<Created, ApiError> {
    let post = |labels: bool| {
        let mut payload = serde_json::json!({ "title": title, "body": body });
        if labels {
            payload["labels"] = serde_json::json!(["feedback"]);
        }
        ureq::post(format!("{}/repos/{repo}/issues", ep.api))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", &format!("Bearer {token}"))
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send_json(&payload)
    };
    let mut resp = match post(true) {
        Err(ureq::Error::StatusCode(422)) => post(false),
        r => r,
    }
    .map_err(api_error)?;
    let v: serde_json::Value = resp.body_mut().read_json().map_err(|e| ApiError::Other(e.to_string()))?;
    Ok(Created {
        issue_url: v["html_url"].as_str().unwrap_or_default().to_string(),
        number: v["number"].as_u64().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    /// A request the fake GitHub received.
    #[derive(Debug)]
    struct Seen {
        method: String,
        url: String,
        auth: Option<String>,
        body: String,
    }

    /// A local server that answers each request with the next (status, json) and reports what it
    /// got. Returns endpoints pointing at it.
    fn fake_github(answers: Vec<(u16, &'static str)>) -> (Endpoints, mpsc::Receiver<Seen>) {
        let server = tiny_http::Server::http("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", server.server_addr().to_ip().expect("ip address"));
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for (status, json) in answers {
                let Ok(mut req) = server.recv() else { return };
                let mut body = String::new();
                req.as_reader().read_to_string(&mut body).expect("read body");
                let auth = req.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.to_string());
                let seen = Seen { method: req.method().to_string(), url: req.url().to_string(), auth, body };
                tx.send(seen).expect("send");
                let header = tiny_http::Header::from_bytes("Content-Type", "application/json").expect("header");
                req.respond(tiny_http::Response::from_string(json).with_status_code(status).with_header(header))
                    .expect("respond");
            }
        });
        (Endpoints { web: base.clone(), api: format!("{base}/api") }, rx)
    }

    fn code(expires_in: u64) -> DeviceCode {
        DeviceCode {
            device_code: "dev123".into(),
            user_code: "ABCD-1234".into(),
            verification_uri: "https://github.com/login/device".into(),
            expires_in,
            interval: 5,
        }
    }

    #[test]
    fn start_returns_the_code_to_show() {
        let (ep, seen) = fake_github(vec![(
            200,
            r#"{"device_code":"dev123","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":899,"interval":5}"#,
        )]);
        assert_eq!(start(&ep, "Iv1.client").unwrap(), DeviceCode { expires_in: 899, ..code(0) });
        let req = seen.recv().unwrap();
        assert_eq!((req.method.as_str(), req.url.as_str()), ("POST", "/login/device/code"));
        assert!(req.body.contains("client_id=Iv1.client"), "{}", req.body);
    }

    #[test]
    fn start_explains_a_disabled_device_flow() {
        let (ep, _seen) = fake_github(vec![(200, r#"{"error":"device_flow_disabled"}"#)]);
        assert_eq!(start(&ep, "x").unwrap_err(), "GitHub login is not enabled for this app");
    }

    #[test]
    fn waiting_polls_until_approved_and_slows_down_when_asked() {
        let (ep, seen) = fake_github(vec![
            (200, r#"{"error":"authorization_pending"}"#),
            (200, r#"{"error":"slow_down","interval":10}"#),
            (200, r#"{"access_token":"ghu_token","token_type":"bearer"}"#),
        ]);
        let slept = std::cell::RefCell::new(vec![]);
        let token = wait_for_token(&ep, "cid", &code(900), &|| false, &|d| slept.borrow_mut().push(d.as_secs()));
        assert_eq!(token.unwrap(), "ghu_token");
        assert_eq!(*slept.borrow(), vec![5, 5, 10]);
        let req = seen.recv().unwrap();
        assert_eq!(req.url, "/login/oauth/access_token");
        assert!(req.body.contains("device_code=dev123"), "{}", req.body);
        assert!(req.body.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"), "{}", req.body);
    }

    #[test]
    fn slow_down_without_interval_adds_five_seconds() {
        let (ep, _seen) = fake_github(vec![(200, r#"{"error":"slow_down"}"#), (200, r#"{"access_token":"t"}"#)]);
        let slept = std::cell::RefCell::new(vec![]);
        wait_for_token(&ep, "cid", &code(900), &|| false, &|d| slept.borrow_mut().push(d.as_secs())).unwrap();
        assert_eq!(*slept.borrow(), vec![5, 10]);
    }

    #[test]
    fn waiting_stops_when_denied_cancelled_or_expired() {
        let (ep, _seen) = fake_github(vec![(200, r#"{"error":"access_denied"}"#)]);
        let r = wait_for_token(&ep, "cid", &code(900), &|| false, &|_| {});
        assert_eq!(r.unwrap_err(), "the login was cancelled on GitHub");

        // Cancelled: no request is made at all.
        let (ep, seen) = fake_github(vec![]);
        let r = wait_for_token(&ep, "cid", &code(900), &|| true, &|_| {});
        assert_eq!(r.unwrap_err(), "login cancelled");
        assert!(seen.try_recv().is_err());

        // Expired: after expires_in seconds of polling it gives up by itself.
        let pending = r#"{"error":"authorization_pending"}"#;
        let (ep, seen) = fake_github(vec![(200, pending); 3]);
        let r = wait_for_token(&ep, "cid", &code(12), &|| false, &|_| {});
        assert_eq!(r.unwrap_err(), "the code expired; start the login again");
        assert_eq!(seen.iter().count(), 3);
    }

    #[test]
    fn user_login_reads_the_name_and_sends_the_token() {
        let (ep, seen) = fake_github(vec![(200, r#"{"login":"octocat","id":1}"#)]);
        assert_eq!(user_login(&ep, "ghu_t").unwrap(), "octocat");
        let req = seen.recv().unwrap();
        assert_eq!((req.method.as_str(), req.url.as_str()), ("GET", "/api/user"));
        assert_eq!(req.auth.as_deref(), Some("Bearer ghu_t"));
    }

    #[test]
    fn a_revoked_token_reads_as_unauthorized() {
        let (ep, _seen) = fake_github(vec![(401, r#"{"message":"Bad credentials"}"#)]);
        assert_eq!(user_login(&ep, "old").unwrap_err(), ApiError::Unauthorized);
        let (ep, _seen) = fake_github(vec![(401, r#"{"message":"Bad credentials"}"#)]);
        assert_eq!(create_issue(&ep, "o/r", "old", "t", "b").unwrap_err(), ApiError::Unauthorized);
        assert_eq!(ApiError::Unauthorized.to_string(), "your GitHub login has expired; log in again");
    }

    #[test]
    fn create_issue_files_with_the_feedback_label() {
        let (ep, seen) = fake_github(vec![(201, r#"{"number":42,"html_url":"https://github.com/o/r/issues/42"}"#)]);
        let created = create_issue(&ep, "o/r", "ghu_t", "Feedback: hi", "body").unwrap();
        assert_eq!(created, Created { issue_url: "https://github.com/o/r/issues/42".into(), number: 42 });
        let req = seen.recv().unwrap();
        assert_eq!((req.method.as_str(), req.url.as_str()), ("POST", "/api/repos/o/r/issues"));
        assert_eq!(req.auth.as_deref(), Some("Bearer ghu_t"));
        let sent: serde_json::Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(sent, serde_json::json!({"title": "Feedback: hi", "body": "body", "labels": ["feedback"]}));
    }

    #[test]
    fn create_issue_retries_without_label_when_it_is_refused() {
        let (ep, seen) = fake_github(vec![
            (422, r#"{"message":"Validation Failed"}"#),
            (201, r#"{"number":7,"html_url":"https://github.com/o/r/issues/7"}"#),
        ]);
        assert_eq!(create_issue(&ep, "o/r", "t", "a", "b").unwrap().number, 7);
        let bodies: Vec<serde_json::Value> = seen.iter().map(|s| serde_json::from_str(&s.body).unwrap()).collect();
        assert!(bodies[0].get("labels").is_some());
        assert!(bodies[1].get("labels").is_none());
    }

    #[test]
    fn issue_text_matches_the_feedback_proxy() {
        let r = Report {
            message: "  Sorting is slow\nwith 1M rows  ",
            version: "0.3.8",
            os: "windows",
            os_version: "11",
            arch: "x86_64",
        };
        let (title, body) = issue_text(&r);
        assert_eq!(title, "Feedback: Sorting is slow");
        assert_eq!(
            body,
            "Sorting is slow\nwith 1M rows\n\n---\n**App version:** 0.3.8\n**OS:** windows 11 (x86_64)\n\n\
             _Sent from the in-app feedback button._\n<!-- speedsheet-feedback -->"
        );
    }

    #[test]
    fn issue_text_caps_long_and_odd_input() {
        let long = "é".repeat(20_000);
        let r = Report { message: &long, version: "", os: "", os_version: "", arch: "" };
        let (title, body) = issue_text(&r);
        assert_eq!(title.chars().count(), "Feedback: ".len() + 80);
        assert!(body.starts_with(&"é".repeat(MAX_MESSAGE)));
        assert!(!body.contains(&"é".repeat(MAX_MESSAGE + 1)));
        assert!(body.contains("**App version:** unknown\n**OS:** unknown  (?)"));
        let r = Report { message: "\n\n  second line", version: "1", os: "macos", os_version: "15", arch: "aarch64" };
        assert_eq!(issue_text(&r).0, "Feedback: second line");
        let r = Report { message: " ", version: "1", os: "macos", os_version: "15", arch: "aarch64" };
        assert_eq!(issue_text(&r).0, "Feedback");
    }
}
