import { describe, expect, it } from "vitest";
import { dayLong, dayShort, time } from "./format";
import { eventLength, eventWhen, lengthText } from "./event-times";

describe("eventLength", () => {
  it("keeps a same-day length", () => {
    expect(eventLength("2026-12-10", "09:00", "10:30")).toBe(5400);
  });
  it("counts an end before the start as the next day", () => {
    expect(eventLength("2026-12-10", "23:00", "01:00")).toBe(7200);
  });
  it("keeps a zero-length event at zero", () => {
    expect(eventLength("2026-12-10", "09:00", "09:00")).toBe(0);
  });
});

describe("lengthText", () => {
  it("reads minutes, hours and both", () => {
    expect(lengthText(45 * 60)).toBe("45m");
    expect(lengthText(3600)).toBe("1h");
    expect(lengthText(90 * 60)).toBe("1h 30m");
    expect(lengthText(0)).toBe("0m");
  });
});

describe("eventWhen", () => {
  const at = (day: number, hour = 0) => new Date(2026, 11, day, hour).getTime() / 1000;

  it("names one all-day date, not the midnight it ends on", () => {
    expect(eventWhen({ start: at(9), end: at(10), all_day: true })).toBe(dayLong(at(9) * 1000));
  });
  it("gives both ends of an all-day event over several days", () => {
    expect(eventWhen({ start: at(9), end: at(12), all_day: true })).toBe(`${dayShort(at(9) * 1000)} – ${dayShort(at(11) * 1000)}`);
  });
  it("gives the length of a timed event", () => {
    expect(eventWhen({ start: at(9, 15), end: at(9, 16), all_day: false })).toBe(`${dayLong(at(9) * 1000)} · ${time(at(9, 15) * 1000)} – ${time(at(9, 16) * 1000)} · 1h`);
  });
  it("names both days when it runs past midnight", () => {
    expect(eventWhen({ start: at(9, 22), end: at(10, 1), all_day: false })).toBe(`${dayShort(at(9) * 1000)}, ${time(at(9, 22) * 1000)} – ${dayShort(at(10) * 1000)}, ${time(at(10, 1) * 1000)} · 3h`);
  });
});
