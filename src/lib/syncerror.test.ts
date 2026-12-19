import { describe, expect, it } from "vitest";
import { friendlyGoogleSignInError, friendlySyncError, needsSignIn } from "./syncerror";

describe("friendlySyncError", () => {
  it("suggests reconnecting an unreadable calendar without Google sign-in", () => {
    expect(needsSignIn("CALENDAR_LINK_UNAVAILABLE")).toBe(false);
    expect(friendlySyncError("CALENDAR_LINK_UNAVAILABLE")).toContain("reconnect the calendar");
  });

  it("never shows the raw sign-in marker", () => {
    expect(needsSignIn("SIGN_IN_AGAIN")).toBe(true);
    expect(friendlySyncError("SIGN_IN_AGAIN")).not.toContain("SIGN_IN_AGAIN");
    expect(friendlySyncError("SIGN_IN_AGAIN")).toMatch(/Sign in again/);
  });
  it("asks for every box when Google left a permission out", () => {
    expect(needsSignIn("MISSING_PERMISSION")).toBe(true);
    expect(friendlySyncError("MISSING_PERMISSION")).toMatch(/tick every box/);
    expect(friendlySyncError("MISSING_PERMISSION")).not.toContain("MISSING_PERMISSION");
    expect(friendlyGoogleSignInError("MISSING_PERMISSION")).toMatch(/tick every box/);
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

describe("friendlyGoogleSignInError", () => {
  it("tells a cancel apart from a missing test user, an expired grant and no network", () => {
    expect(friendlyGoogleSignInError("Google said: access_denied")).toMatch(/cancelled/);
    expect(friendlyGoogleSignInError("Sign-in timed out after 5 minutes.")).toMatch(/test user/);
    expect(friendlyGoogleSignInError("SIGN_IN_AGAIN")).toMatch(/sign in again/);
    expect(friendlyGoogleSignInError("offline: error sending request for url (https://oauth2.googleapis.com/token)")).toMatch(/internet/);
  });
  it("never shows raw Google text", () => {
    const s = friendlyGoogleSignInError('Google refused the sign-in (401): {"error":"invalid_client","secret":"GOCSPX-abc"}');
    expect(s).not.toContain("GOCSPX");
    expect(s).toMatch(/key/);
  });
});
