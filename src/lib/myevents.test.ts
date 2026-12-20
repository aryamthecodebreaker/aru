import { describe, expect, it } from "vitest";
import { editorTimes, fromInputs, myEventId, toInputs } from "./myevents";

const at = (y: number, m: number, d: number, h = 0, min = 0) => Math.floor(new Date(y, m - 1, d, h, min).getTime() / 1000);

describe("my events", () => {
  it("reads the saved id only from Aru's own events", () => {
    expect(myEventId({ account: "local", id: "local:42@1765000000" })).toBe(42);
    expect(myEventId({ account: "a@b.com", id: "local:42@1" })).toBeNull();
    expect(myEventId({ account: "local", id: "weird" })).toBeNull();
  });

  it("round-trips date and time inputs in local time", () => {
    const s = at(2026, 12, 11, 16, 0);
    expect(toInputs(s)).toEqual({ date: "2026-12-11", time: "16:00" });
    expect(fromInputs("2026-12-11", "16:00")).toBe(s);
    expect(fromInputs("", "16:00")).toBeNaN();
  });

  it("rejects dates and times that roll over, and a blank end time", () => {
    expect(fromInputs("2026-02-30", "10:00")).toBeNaN();
    expect(fromInputs("2026-12-11", "99:99")).toBeNaN();
    // A blank end time means midnight, which is the next day's 00:00 (a 14-hour event from 10:00).
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "10:00", to: "", allDay: false })).toEqual({ start: at(2026, 12, 11, 10), end: at(2026, 12, 12, 0) });
    // 24:00 keeps its old meaning: the next day's midnight.
    expect(fromInputs("2026-12-11", "24:00")).toBe(at(2026, 12, 12, 0));
  });

  it("a 4 to 5 pm meeting", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "16:00", to: "17:00", allDay: false })).toEqual({ start: at(2026, 12, 11, 16), end: at(2026, 12, 11, 17) });
  });

  it("an end before the start runs past midnight", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "23:00", to: "01:00", allDay: false })).toEqual({ start: at(2026, 12, 11, 23), end: at(2026, 12, 12, 1) });
  });

  it("all-day events end the midnight after their last day", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "2026-12-11", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 11), end: at(2026, 12, 12) });
    expect(editorTimes({ date: "2026-12-30", endDate: "2027-01-02", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 30), end: at(2027, 1, 3) });
    // A last day before the first is ignored.
    expect(editorTimes({ date: "2026-12-11", endDate: "2026-12-01", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 11), end: at(2026, 12, 12) });
  });
});
