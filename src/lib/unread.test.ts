import { describe, expect, it } from "vitest";
import { unreadTotal } from "./unread";

const unread = (account: string, primary: number, error: string | null = null) => ({
  account,
  primary,
  inbox: primary,
  error,
});

describe("unreadTotal", () => {
  it("adds every account's unread count", () => {
    expect(unreadTotal([unread("a@x.com", 2), unread("b@x.com", 3)])).toBe(5);
  });

  it("ignores accounts whose last sync failed", () => {
    expect(unreadTotal([unread("a@x.com", 2), unread("b@x.com", 4, "auth")])).toBe(2);
    expect(unreadTotal([unread("a@x.com", 7, "offline")])).toBe(0);
  });

  it("is zero without accounts", () => {
    expect(unreadTotal([])).toBe(0);
  });
});
