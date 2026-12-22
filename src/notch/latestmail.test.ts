import { describe, expect, it } from "vitest";
import type { MessageSummary } from "../lib/api";
import { listable, mailKey, mergeLatest } from "./latestmail";

const msg = (account: string, id: string, date: number) => ({ account, id, date }) as MessageSummary;
const ids = (list: MessageSummary[]) => list.map((m) => m.id);

describe("the newest unread mail kept for the notch", () => {
  it("leaves out accounts that are signed out or failed their last check", () => {
    const accounts = ["a@x.com", "b@x.com", "c@x.com"].map((email) => ({ email, needs_auth: email === "b@x.com" }));
    expect(listable(accounts, { failing: ["c@x.com"] })).toEqual(["a@x.com"]);
  });

  it("asks for a new list when any account's count or the accounts change", () => {
    const row = (account: string, primary: number) => ({ account, primary });
    const base = mailKey(["a", "b"], [row("a", 2), row("b", 1)]);
    expect(mailKey(["a", "b"], [row("b", 1), row("a", 2)])).toBe(base);
    // One read in A while another arrives in B: the total is the same, the mail isn't.
    expect(mailKey(["a", "b"], [row("a", 1), row("b", 2)])).not.toBe(base);
    expect(mailKey(["a"], [row("a", 2), row("b", 1)])).not.toBe(base);
  });

  it("replaces the mail of accounts that answered, newest first", () => {
    const out = mergeLatest([msg("a", "old", 1)], { messages: [msg("a", "a2", 5), msg("b", "b1", 9)], errors: {} }, ["a", "b"], ["a", "b"]);
    expect(ids(out)).toEqual(["b1", "a2"]);
  });

  it("keeps what it had for an account that didn't answer, and drops removed ones", () => {
    const before = [msg("a", "a1", 3), msg("b", "b1", 8), msg("gone", "g1", 9)];
    const out = mergeLatest(before, { messages: [msg("a", "a2", 5)], errors: { b: "offline" } }, ["a", "b"], ["a", "b"]);
    expect(ids(out)).toEqual(["b1", "a2"]);
  });
});
