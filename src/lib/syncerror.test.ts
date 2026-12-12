import { describe, expect, it } from "vitest";
import { friendlySyncError, needsSignIn } from "./syncerror";

describe("friendlySyncError", () => {
  it("never shows the raw sign-in marker", () => {
    expect(needsSignIn("SIGN_IN_AGAIN")).toBe(true);
    expect(friendlySyncError("SIGN_IN_AGAIN")).not.toContain("SIGN_IN_AGAIN");
    expect(friendlySyncError("SIGN_IN_AGAIN")).toMatch(/Sign in again/);
  });
  it("turns raw network errors into plain words", () => {
    const s = friendlySyncError("offline: error sending request for url (https://gmail.googleapis.com/...)");
    expect(s).not.toContain("googleapis");
    expect(s).toMatch(/internet/);
  });
  it("leaves other messages alone", () => {
    expect(friendlySyncError("Google is rate-limiting requests; try again in a minute.")).toBe("Google is rate-limiting requests; try again in a minute.");
    expect(needsSignIn(null)).toBe(false);
  });
});
