// "Log in with GitHub" in the feedback dialog (optional). Logged in, feedback becomes an issue
// under the user's own GitHub account without leaving the app; otherwise it goes the old way.
// The login uses GitHub's device flow: show a code, the user enters it on github.com once, and
// the app keeps the token in the OS keychain (all of that happens in src-tauri/src/github.rs).
import { native, isTauri, errorText } from "./api";
import { escapeHtml, spawn, toast } from "./ui";
import { accountText, type Account, type LoginCode } from "./github-account";

async function openUrl(url: string) {
  if (isTauri) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else window.open(url, "_blank", "noopener");
}

async function copyText(text: string) {
  if (isTauri) {
    const cb = await import("@tauri-apps/plugin-clipboard-manager");
    await cb.writeText(text);
  } else await navigator.clipboard.writeText(text);
}

/**
 * The account line of one feedback dialog. `changed` runs whenever the login changes (the dialog
 * hides the e-mail field when logged in).
 */
export class AccountLine {
  readonly el = document.createElement("div");
  account: Account;
  private waiting = false;

  constructor(
    available: boolean,
    private changed: () => void,
  ) {
    this.el.className = "meta account";
    this.account = available ? { kind: "loggedOut" } : { kind: "unavailable" };
    this.render();
    if (available) spawn(this.load());
  }

  get login(): string | null {
    return this.account.kind === "loggedIn" ? this.account.login : null;
  }

  private set(a: Account) {
    this.account = a;
    this.render();
    this.changed();
  }

  private async load() {
    const login = await native<string | null>("github_status");
    if (login && this.account.kind === "loggedOut") this.set({ kind: "loggedIn", login });
  }

  /** Read the login again (after a send failed, the token may have been dropped). */
  async refresh() {
    const login = await native<string | null>("github_status");
    if (this.account.kind !== "unavailable") this.set(login ? { kind: "loggedIn", login } : { kind: "loggedOut" });
  }

  private render() {
    const { before, after } = accountText(this.account);
    this.el.hidden = this.account.kind === "unavailable";
    const button = (label: string, action: () => Promise<void>) => {
      const b = document.createElement("button");
      b.className = "link";
      b.type = "button";
      b.textContent = label;
      b.onclick = () => spawn(action());
      return b;
    };
    const parts: (string | Node)[] = [before];
    if (this.account.kind === "loggedOut") parts.push(button("Log in with GitHub", () => this.logIn()));
    if (this.account.kind === "waiting") {
      const code = this.account.code;
      parts.push(button("Open again", () => this.openGithub(code)), " · ", button("Cancel", () => this.cancel()));
    }
    if (this.account.kind === "loggedIn") parts.push(button("Log out", () => this.logOut()));
    parts.push(after);
    this.el.replaceChildren(...parts);
  }

  private async openGithub(code: LoginCode) {
    await copyText(code.userCode).catch(console.error);
    await openUrl(code.verificationUri);
  }

  private async logIn() {
    const code = await native<LoginCode>("github_login_start");
    if (!code) return;
    this.waiting = true;
    this.set({ kind: "waiting", code });
    await this.openGithub(code).catch(console.error);
    try {
      const login = await native<string>("github_login_finish");
      if (this.waiting && login) this.set({ kind: "loggedIn", login });
    } catch (e) {
      if (this.waiting) {
        this.set({ kind: "loggedOut" });
        toast(`GitHub login failed: ${escapeHtml(errorText(e))}`, 6000);
      }
    } finally {
      this.waiting = false;
    }
  }

  /** Stop a login that waits for the user (also when the dialog closes). */
  async cancel() {
    if (!this.waiting) return;
    this.waiting = false;
    this.set({ kind: "loggedOut" });
    await native("github_login_cancel");
  }

  private async logOut() {
    await native("github_logout");
    this.set({ kind: "loggedOut" });
  }
}
