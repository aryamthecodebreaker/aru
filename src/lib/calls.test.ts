import { describe, expect, it } from "vitest";
import type { CalEvent } from "./api";
import { joinableCalls, nowOrNext, revalidate } from "./calls";

const now = new Date(2026, 11, 16, 14, 0).getTime();
const ev = (id: string, title: string, startMin: number, durMin: number, meet = "", extra: Partial<CalEvent> = {}): CalEvent => ({
  account: "me@x.com",
  calendar: "",
  color: "",
  id,
  title,
  location: "",
  description: "",
  start: (now + startMin * 60_000) / 1000,
  end: (now + (startMin + durMin) * 60_000) / 1000,
  all_day: false,
  link: "",
  meet,
  ...extra,
});
const MEET = "https://meet.google.com/abc-defg-hij";
const ZOOM = "https://zoom.us/j/123";

describe("calls", () => {
  it("shows the focus block now and offers the call in four minutes", () => {
    const events = [ev("f", "Focus block", -30, 120), ev("d", "Design review", 4, 30, MEET)];
    expect(nowOrNext(events, now)?.title).toBe("Focus block");
    expect(joinableCalls(events, now).map((c) => c.title)).toEqual(["Design review"]);
  });

  it("doesn't show a holiday days away as up next", () => {
    const holiday = ev("h", "Holiday", 7 * 60 * 24, 24 * 60, "", { all_day: true });
    expect(nowOrNext([holiday], now)).toBeUndefined();
    const today = ev("t", "Holiday today", -14 * 60, 24 * 60, "", { all_day: true });
    expect(nowOrNext([holiday, today], now)?.title).toBe("Holiday today");
    expect(nowOrNext([holiday, ev("m", "Standup", 60 * 30, 15)], now)?.title).toBe("Standup");
  });

  it("lists two simultaneous calls instead of guessing", () => {
    const calls = joinableCalls([ev("a", "Standup", 5, 15, MEET), ev("b", "Client", 5, 30, ZOOM, { account: "work@x.com" })], now);
    expect(calls.map((c) => [c.title, c.source])).toEqual([
      ["Client", "work@x.com"],
      ["Standup", "me@x.com"],
    ]);
  });

  it("skips all-day, finished, far-off and link-less events", () => {
    const events = [ev("a", "Holiday", -60, 24 * 60, MEET, { all_day: true }), ev("b", "Done", -60, 30, MEET), ev("c", "Later", 40, 30, MEET), ev("d", "No link", 2, 30)];
    expect(joinableCalls(events, now)).toEqual([]);
  });

  it("finds a link in the location, and merges a call shown on two calendars", () => {
    const a = ev("a", "Sync", 3, 30, "", { location: ZOOM });
    const b = { ...a, account: "other@x.com", id: "z" };
    expect(joinableCalls([a, b], now)).toHaveLength(1);
  });

  it("comes into range at the 15-minute boundary", () => {
    const events = [ev("a", "Review", 16, 30, MEET)];
    expect(joinableCalls(events, now)).toHaveLength(0);
    expect(joinableCalls(events, now + 60_000)).toHaveLength(1);
  });

  it("revalidates before launch", () => {
    const e = ev("a", "Review", 4, 30, MEET);
    const [call] = joinableCalls([e], now);
    expect(revalidate(call, [{ ...e, meet: ZOOM }], now)).toEqual({ call: { ...call, url: ZOOM } });
    expect(revalidate(call, [], now)).toEqual({ gone: "Review was moved or cancelled." });
    expect(revalidate(call, [{ ...e, meet: "" }], now)).toEqual({ gone: "Review no longer has a call link." });
    expect(revalidate(call, [e], now + 40 * 60_000)).toEqual({ gone: "Review has ended." });
  });
});
