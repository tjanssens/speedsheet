//! Links in cells: hyperlinks kept from the file, and following the link of a cell. A cell links
//! somewhere when it has a hyperlink, holds a `HYPERLINK` formula, or its text is a web or mail
//! address (Excel turns those into hyperlinks as you type them).

use serde::Serialize;

use crate::formula::parser::Expr;
use crate::sheet::Cell;
use crate::value::Value;
use crate::workbook::Workbook;

/// A hyperlink on a cell, as an xlsx file stores it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Hyperlink {
    /// Where it points outside the workbook: a web or mail address, or a file. Empty for a link
    /// to a place in the workbook.
    pub target: String,
    /// A place in the workbook (`Sheet2!A1`, a defined name), or the part after `#` of `target`.
    pub location: String,
    /// Shown when the mouse is over the cell.
    pub tooltip: String,
}

/// Excel's limits on a hyperlink: longer ones cannot be written back.
const MAX_URL: usize = 2079;
const MAX_TOOLTIP: usize = 255;

impl Hyperlink {
    /// The link as rust_xlsxwriter writes it (`internal:Sheet2!A1`, `https://…#part`,
    /// `file:///…`), None when an xlsx file cannot hold it.
    pub fn to_xlsx(&self) -> Option<String> {
        let (t, l) = (self.target.as_str(), self.location.as_str());
        let link = if t.is_empty() {
            if l.is_empty() {
                return None;
            }
            format!("internal:{l}")
        } else {
            let base = if t.contains("://") || t.starts_with("mailto:") { t.to_string() } else { format!("file:///{t}") };
            if l.is_empty() {
                base
            } else {
                format!("{base}#{l}")
            }
        };
        let fits = t.encode_utf16().count() <= MAX_URL
            && l.encode_utf16().count() <= MAX_URL
            && self.tooltip.encode_utf16().count() <= MAX_TOOLTIP
            && !link.chars().any(char::is_control);
        fits.then_some(link)
    }
}

/// What following a cell's link does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Follow {
    /// Open a web page or a new mail (http, https and mailto only).
    Web { url: String },
    /// Go to a cell of this workbook (a sheet row, as in the row header).
    Cell { sheet: usize, row: usize, col: usize },
    /// A link SpeedSheet does not follow, such as a file on disk: the UI shows where it points.
    Other { target: String },
}

/// The web or mail address a text is, as a URL. Only whole texts without spaces count.
pub fn web_address(text: &str) -> Option<String> {
    let t = text.trim();
    // The prefix first: this runs for every text cell the grid shows.
    let www = starts_with_ci(t, "www.");
    let prefix = if www { 4 } else { WEB.iter().find(|p| starts_with_ci(t, p))?.len() };
    if t.len() == prefix || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(if www { format!("https://{t}") } else { t.to_string() })
}

/// The schemes SpeedSheet opens.
const WEB: [&str; 3] = ["https://", "http://", "mailto:"];

fn starts_with_ci(t: &str, prefix: &str) -> bool {
    t.get(..prefix.len()).is_some_and(|h| h.eq_ignore_ascii_case(prefix))
}

/// Whether the grid should show a cell as a link (cheap: no formula is evaluated).
pub fn looks_like_link(cell: &Cell) -> bool {
    match cell {
        Cell::Formula(f) => f.src.get(..10).is_some_and(|s| s.eq_ignore_ascii_case("HYPERLINK(")),
        Cell::Value(Value::Text(t)) => web_address(t).is_some(),
        _ => false,
    }
}

impl Workbook {
    /// Where the link of a cell (data row) leads, None when the cell has no link.
    pub fn follow_link(&self, sheet: usize, row: usize, col: usize) -> Option<Follow> {
        let sh = self.sheets.get(sheet)?;
        if let Some(h) = sh.links.get(&(row as u32, col as u32)) {
            if h.target.is_empty() {
                return Some(self.go_to(sheet, &h.location).unwrap_or(Follow::Other { target: h.location.clone() }));
            }
            let target = if h.location.is_empty() { h.target.clone() } else { format!("{}#{}", h.target, h.location) };
            return Some(classify(target));
        }
        match sh.cell(row, col) {
            Cell::Formula(f) => {
                let target = self.hyperlink_formula_target(sheet, row, col, &f.src)?;
                Some(match target.strip_prefix('#') {
                    Some(place) => self.go_to(sheet, place).unwrap_or(Follow::Other { target }),
                    None => classify(target),
                })
            }
            Cell::Value(Value::Text(t)) => web_address(t).map(|url| Follow::Web { url }),
            _ => None,
        }
    }

    /// The first argument of a `HYPERLINK(...)` formula, evaluated where the formula is.
    fn hyperlink_formula_target(&self, sheet: usize, row: usize, col: usize, src: &str) -> Option<String> {
        let Ok(Expr::Call(name, args)) = crate::formula::parser::parse(src) else { return None };
        if !name.eq_ignore_ascii_case("HYPERLINK") {
            return None;
        }
        let first = args.first()?;
        match crate::formula::evaluate_expr(self, sheet, row as u32, col as u32, first) {
            Value::Text(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
            _ => None,
        }
    }

    /// A place in the workbook (`Sheet2!B5`, `'My sheet'!A1:C3`, `B5`, a defined name) as seen
    /// from `sheet`.
    fn go_to(&self, sheet: usize, place: &str) -> Option<Follow> {
        self.place(sheet, place, 0).map(|(sheet, row, col)| Follow::Cell { sheet, row, col })
    }

    fn place(&self, sheet: usize, place: &str, depth: u8) -> Option<(usize, usize, usize)> {
        let p = place.trim().trim_start_matches('=');
        let (sheet_name, addr) = match p.rsplit_once('!') {
            Some((s, a)) => {
                let s = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).map_or(s.to_string(), |q| q.replace("''", "'"));
                (Some(s), a)
            }
            None => (None, p),
        };
        let target = self.sheet_index_for(sheet_name.as_deref(), sheet)?;
        let first = addr.split(':').next().unwrap_or(addr);
        if let Some((r, c)) = crate::layout::parse_ref(first) {
            return ((r as usize) < crate::MAX_ROWS && (c as usize) < crate::MAX_COLS)
                .then_some((target, r as usize, c as usize));
        }
        // A defined name: follow its definition (a name may point at a name, up to three deep).
        if sheet_name.is_none() && depth < 3 {
            let def = self.name_formula(addr, sheet)?.to_string();
            return self.place(sheet, &def, depth + 1);
        }
        None
    }
}

/// A link that leaves the workbook: web and mail addresses are opened, anything else is not.
fn classify(target: String) -> Follow {
    match web_address(&target) {
        Some(url) => Follow::Web { url },
        // Hyperlinks in files may hold spaces; the scheme is what decides.
        None if is_web(&target) && !target.chars().any(char::is_control) => Follow::Web { url: target },
        None => Follow::Other { target },
    }
}

fn is_web(t: &str) -> bool {
    WEB.iter().any(|p| starts_with_ci(t, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_addresses() {
        assert_eq!(web_address("https://example.com/a?b=1").as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(web_address("  HTTP://x.be ").as_deref(), Some("HTTP://x.be"));
        assert_eq!(web_address("www.example.com").as_deref(), Some("https://www.example.com"));
        assert_eq!(web_address("mailto:tom@example.com").as_deref(), Some("mailto:tom@example.com"));
        for no in [
            "",
            "www.",
            "https://",
            "see https://x.be",
            "file:///C:/x.exe",
            "javascript:alert(1)",
            "ftp://x",
            "x.be",
            "https://x\u{1}.be",
        ] {
            assert_eq!(web_address(no), None, "{no}");
        }
    }

    #[test]
    fn xlsx_form() {
        let h = |t: &str, l: &str| Hyperlink { target: t.into(), location: l.into(), tooltip: String::new() };
        assert_eq!(h("https://x.be", "").to_xlsx().as_deref(), Some("https://x.be"));
        assert_eq!(h("https://x.be/p", "top").to_xlsx().as_deref(), Some("https://x.be/p#top"));
        assert_eq!(h("", "Sheet2!A1").to_xlsx().as_deref(), Some("internal:Sheet2!A1"));
        assert_eq!(h("other.xlsx", "").to_xlsx().as_deref(), Some("file:///other.xlsx"));
        assert_eq!(h("", "").to_xlsx(), None);
        assert_eq!(h(&"x".repeat(MAX_URL + 1), "").to_xlsx(), None);
        assert!(h(&format!("https://{}", "x".repeat(MAX_URL - 8)), "").to_xlsx().is_some());
        let long_tip = Hyperlink { tooltip: "t".repeat(MAX_TOOLTIP + 1), ..h("https://x.be", "") };
        assert_eq!(long_tip.to_xlsx(), None);
        let tip = Hyperlink { tooltip: "t".repeat(MAX_TOOLTIP), ..h("https://x.be", "") };
        assert!(tip.to_xlsx().is_some());
        assert_eq!(h("https://x.be/\u{7}", "").to_xlsx(), None);
    }

    #[test]
    fn only_web_and_mail_are_opened() {
        assert_eq!(classify("https://x.be/a b".into()), Follow::Web { url: "https://x.be/a b".into() });
        assert_eq!(classify("mailto:a@b.c".into()), Follow::Web { url: "mailto:a@b.c".into() });
        for other in ["file:///C:/evil.exe", "C:\\x\\y.xlsx", "javascript:alert(1)", "\\\\server\\share\\a.bat"] {
            assert_eq!(classify(other.into()), Follow::Other { target: other.into() });
        }
    }
}
