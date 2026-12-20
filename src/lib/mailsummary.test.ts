import { describe, expect, it } from "vitest";
import type { Unread } from "./api";
import { mailCopy, mailTicker, summarizeUnread } from "./mailsummary";

const acct = (email: string, needs_auth = false) => ({ email, needs_auth });
const row = (account: string, primary: number, error: string | null = null): Unread => ({ account, primary, inbox: primary, error });
const clock = (ms: number) => new Date(ms).toISOString().slice(11, 16);

describe("summarizeUnread", () => {
  it("with no accounts there is nothing to say", () => {
    const s = summarizeUnread([], null);
    expect(s.state).toBe("none");
    expect(mailTicker(s)).toBeNull();
  });

  it("does not flash a zero before the first check answers", () => {
    const s = summarizeUnread([acct("a"), acct("b")], null);
    expect(s.state).toBe("checking");
    expect(mailCopy(s, clock).led).toBeNull();
    expect(mailTicker(s)).toBeNull();
  });

  it("two successful checks with zero Primary is clear", () => {
    const s = summarizeUnread([acct("a"), acct("b")], [row("a", 0), row("b", 0)]);
    expect(s).toMatchObject({ state: "ok", total: 0, checked: 2, expected: 2 });
    expect(mailCopy(s, clock).line).toBe("Primary clear · 2 accounts checked");
    expect(mailTicker(s)).toBe("INBOX CLEAR");
  });

  it("one success and one failure says how much was checked", () => {
    const s = summarizeUnread([acct("a"), acct("b")], [row("a", 4), row("b", 0, "SIGN_IN_AGAIN")]);
    expect(s).toMatchObject({ state: "partial", total: 4, checked: 1, expected: 2, failing: ["b"] });
    expect(mailCopy(s, clock).line).toBe("unread · 1 of 2 checked · 1 account needs attention");
    expect(mailTicker(s)).toBe("4 UNREAD · 1 OF 2");
  });

  it("both failed is unavailable, never all read (review p.9)", () => {
    const s = summarizeUnread([acct("a"), acct("b")], [row("a", 0, "SIGN_IN_AGAIN"), row("b", 0, "SIGN_IN_AGAIN")]);
    expect(s.state).toBe("unavailable");
    const c = mailCopy(s, clock);
    expect(c.led).toBeNull();
    expect(c.label).toBe("Mail unavailable");
    expect(c.line).toBe("Mail unavailable · 2 accounts need attention");
    expect(mailTicker(s)).toBe("MAIL UNAVAILABLE");
  });

  it("keeps the last good time when a refresh fails", () => {
    const at = Date.UTC(2026, 11, 16, 9, 12);
    const s = summarizeUnread([acct("a")], [row("a", 0, "offline: timed out")], { a: at });
    expect(s.lastGood).toBe(at);
    expect(mailCopy(s, clock).line).toBe("Mail unavailable · last checked 09:12 · 1 account needs attention");
  });

  it("an account marked signed out is not counted even with a stale row", () => {
    const s = summarizeUnread([acct("a"), acct("b", true)], [row("a", 1), row("b", 7)]);
    expect(s).toMatchObject({ state: "partial", total: 1, failing: ["b"] });
  });

  it("ignores rows for removed accounts and counts each account once", () => {
    const s = summarizeUnread([acct("a")], [row("a", 2), row("a", 2), row("gone", 9)]);
    expect(s).toMatchObject({ state: "ok", total: 2, checked: 1, expected: 1 });
  });

  it("a newly added account waits for its first check", () => {
    const s = summarizeUnread([acct("a"), acct("new")], [row("a", 3)]);
    expect(s).toMatchObject({ state: "partial", total: 3, checked: 1, expected: 2, failing: [] });
    expect(summarizeUnread([acct("new")], [row("a", 3)]).state).toBe("checking");
  });

  it("keeps the mixed-account numeric sum", () => {
    const s = summarizeUnread([acct("a"), acct("b")], [row("a", 3), row("b", 1)]);
    expect(s.total).toBe(4);
    expect(mailTicker(s)).toBe("4 UNREAD");
  });

  it("matches account emails case-insensitively", () => {
    const s = summarizeUnread([acct("User@Example.com")], [row("user@example.com", 3)]);
    expect(s).toMatchObject({ state: "ok", total: 3, checked: 1, expected: 1, failing: [] });
  });

  it("matches last-good times case-insensitively", () => {
    const at = Date.UTC(2026, 11, 16, 9, 12);
    const s = summarizeUnread([acct("User@Example.com")], [row("user@example.com", 0, "offline")], { "user@example.com": at });
    expect(s.lastGood).toBe(at);
  });
});
