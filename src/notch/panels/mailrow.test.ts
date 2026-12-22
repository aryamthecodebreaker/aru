import { describe, expect, it } from "vitest";
import { rowAction, whyNoMail } from "./google";

const g = { kind: "google" as const, needs_auth: false };
const imap = { kind: "imap" as const, needs_auth: false };

describe("rowAction", () => {
  it("signs a Google account in again when it can't sync", () => {
    expect(rowAction(g, "MISSING_PERMISSION")).toBe("signin");
    expect(rowAction(g, "SIGN_IN_AGAIN")).toBe("signin");
    expect(rowAction(g, "Google error 403: Request had insufficient authentication scopes.")).toBe("signin");
    expect(rowAction({ ...g, needs_auth: true }, null)).toBe("signin");
  });
  it("opens the inbox when it syncs fine or only the network is down", () => {
    expect(rowAction(g, null)).toBe("inbox");
    expect(rowAction(g, "offline: error sending request")).toBe("inbox");
  });
  it("sends an app-password account to Settings", () => {
    expect(rowAction(imap, "LOGIN Invalid credentials")).toBe("settings");
  });
});

describe("whyNoMail", () => {
  const two = [{ email: "a@example.com", needs_auth: false }, { email: "b@example.com", needs_auth: false }];
  it("gives the reason when every account has the same one", () => {
    expect(whyNoMail(two, two.map((a) => ({ account: a.email, error: "offline: no route" })))).toContain("Can't reach the internet");
    expect(whyNoMail([{ email: "a@example.com", needs_auth: true }], [])).toContain("Sign in again");
  });
  it("points to the accounts when the reasons differ or are unknown", () => {
    expect(whyNoMail(two, [{ account: "a@example.com", error: "offline: x" }, { account: "b@example.com", error: "SIGN_IN_AGAIN" }])).toContain("Click an account");
    expect(whyNoMail(two, [])).toContain("Click an account");
  });
});
