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
  it("tells every device, even over a full-screen app, while messages wait", () => {
    const device = (title: string): Waiting => ({ kind: "device", title, body: "10%", art: null });
    const q = [note("Chatter", "a"), device("Mouse"), device("Keyboard")].reduce(hold, [] as Waiting[]);
    const [one, r1] = next(q, true);
    const [two, r2] = next(r1, true);
    expect([one?.title, two?.title]).toEqual(["Mouse", "Keyboard"]);
    expect(next(r2, true)).toEqual([null, r2]);
    expect(next(r2)[0]?.body).toBe("a");
  });
});
