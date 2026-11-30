// What the GitHub account line of the feedback dialog says (see github-login.ts). No DOM or
// Tauri here, so it is unit tested.

export interface LoginCode {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
}

/** What the account line in the feedback dialog shows. */
export type Account =
  | { kind: "unavailable" }
  | { kind: "loggedOut" }
  | { kind: "waiting"; code: LoginCode }
  | { kind: "loggedIn"; login: string };

/** The account line's text around its buttons, per state. Pure, so it is unit tested. */
export function accountText(a: Account): { before: string; after: string } {
  switch (a.kind) {
    case "unavailable":
      return { before: "", after: "" };
    case "loggedOut":
      return { before: "", after: " to send it under your own GitHub name, without opening GitHub (optional)." };
    case "waiting":
      return {
        before: `Enter code ${a.code.userCode} on GitHub (copied, the page is open). Waiting for your approval… `,
        after: "",
      };
    case "loggedIn":
      return { before: `Sending as @${a.login} on GitHub. `, after: "" };
  }
}
