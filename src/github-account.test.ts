import { describe, expect, it } from "vitest";
import { accountText } from "./github-account";

describe("accountText", () => {
  const code = { userCode: "ABCD-1234", verificationUri: "https://github.com/login/device", expiresIn: 899 };

  it("says nothing when the build has no GitHub login", () => {
    expect(accountText({ kind: "unavailable" })).toEqual({ before: "", after: "" });
  });

  it("offers the login as optional", () => {
    expect(accountText({ kind: "loggedOut" }).after).toContain("(optional)");
  });

  it("shows the code to enter while waiting", () => {
    expect(accountText({ kind: "waiting", code }).before).toContain("ABCD-1234");
  });

  it("names the account feedback is sent as", () => {
    expect(accountText({ kind: "loggedIn", login: "octocat" }).before).toBe("Sending as @octocat on GitHub. ");
  });
});
