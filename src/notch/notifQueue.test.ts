import { describe, expect, it } from "vitest";
import { hold, next, type Waiting } from "./notifQueue";

const note = (from: string, body: string): Waiting => ({ kind: "notif", title: "Maya", body, art: null, from });

describe("notifications waiting for the notch", () => {
  it("shows two apps one after the other", () => {
    const q = [note("Chatter", "a"), note("Mail", "b")].reduce(hold, [] as Waiting[]);
    const [first, rest] = next(q);
    expect(first?.body).toBe("a");
    expect(next(rest)).toEqual([note("Mail", "b"), []]);
    expect(next([])).toEqual([null, []]);
  });
  it("keeps one line per app, with its newest message and a count", () => {
    const q = [note("Chatter", "a"), note("Mail", "b"), note("Chatter", "c"), note("Chatter", "d")].reduce(hold, [] as Waiting[]);
    expect(q.map((x) => [x.from, x.body, x.count ?? 1])).toEqual([["Chatter", "d", 3], ["Mail", "b", 1]]);
  });
  it("sums up when many apps are waiting", () => {
    const q = [note("Chatter", "a"), note("Mail", "b"), note("Chatter", "c"), note("Files", "d")].reduce(hold, [] as Waiting[]);
    const [all, rest] = next(q);
    expect([all?.title, all?.body, rest]).toEqual(["4 new notifications", "Chatter, Mail, Files", []]);
  });
});
