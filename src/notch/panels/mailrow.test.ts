import { describe, expect, it } from "vitest";
import { rowAction } from "./google";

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
