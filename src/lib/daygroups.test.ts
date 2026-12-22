import { describe, expect, it } from "vitest";
import { dayShort } from "./format";
import { dayHeading, mailHeading, runs } from "./daygroups";

const now = new Date(2026, 11, 9, 14, 5).getTime();
const on = (month: number, day: number, hour = 9) => new Date(2026, month - 1, day, hour).getTime();

describe("dayHeading", () => {
  it("goes by calendar day, not by hours passed", () => {
    expect(dayHeading(on(12, 9, 0), now)).toBe("Today");
    expect(dayHeading(on(12, 8, 23), now)).toBe("Yesterday");
    expect(dayHeading(on(12, 7), now)).toBe(dayShort(on(12, 7)));
  });
});

describe("mailHeading", () => {
  it("gets coarser with age", () => {
    expect(mailHeading(on(12, 9), now)).toBe("Today");
    expect(mailHeading(on(12, 8), now)).toBe("Yesterday");
    expect(mailHeading(on(12, 3), now)).toBe("Last 7 days");
    expect(mailHeading(on(12, 2), now)).toBe("December 2026");
    expect(mailHeading(on(11, 30), now)).toBe("November 2026");
  });
  it("keeps mail dated slightly ahead of this clock under Today", () => {
    expect(mailHeading(on(12, 10), now)).toBe("Today");
  });
});

describe("runs", () => {
  it("groups neighbours and keeps the order", () => {
    expect(runs([1, 1, 2, 1], String)).toEqual([
      { heading: "1", items: [1, 1] },
      { heading: "2", items: [2] },
      { heading: "1", items: [1] },
    ]);
  });
});
