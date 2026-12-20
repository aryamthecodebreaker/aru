// Daylight saving: a week is 7 calendar dates, not 7 x 24 hours.
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { addDays, hourLabel, mondayOf, wallHours, weekDays } from "./format";

const local = (ms: number) => {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()} ${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;
};

function inZone(tz: string, run: () => void) {
  describe(tz, () => {
    const was = process.env.TZ;
    beforeAll(() => {
      process.env.TZ = tz;
    });
    afterAll(() => {
      if (was === undefined) delete process.env.TZ;
      else process.env.TZ = was;
    });
    run();
  });
}

inZone("America/New_York", () => {
  it("steps over the spring change to the next Monday at midnight", () => {
    const mon = new Date(2026, 2, 2).getTime();
    // The old arithmetic: 7 x 24 h lands at 01:00.
    expect(local(mon + 7 * 86_400_000)).toBe("2026-3-9 1:00");
    expect(local(addDays(mon, 7))).toBe("2026-3-9 0:00");
  });

  it("steps over the autumn change to Monday, not Sunday 23:00", () => {
    const mon = new Date(2026, 9, 26).getTime();
    expect(local(mon + 7 * 86_400_000)).toBe("2026-11-1 23:00");
    const { days, end } = weekDays(mon);
    expect(days.map(local)).toEqual(["2026-10-26 0:00", "2026-10-27 0:00", "2026-10-28 0:00", "2026-10-29 0:00", "2026-10-30 0:00", "2026-10-31 0:00", "2026-11-1 0:00"]);
    expect(local(end)).toBe("2026-11-2 0:00");
    // 169 hours long, still 7 days.
    expect((end - mon) / 3_600_000).toBe(169);
  });

  it("goes forward across the change and back to this week (the Today button)", () => {
    const mon = new Date(2026, 9, 26).getTime();
    const next = addDays(mon, 7);
    // Clock moved to the following Monday morning: Today agrees with Next week.
    expect(mondayOf(new Date(2026, 10, 2, 9).getTime())).toBe(next);
    expect(mondayOf(new Date(2026, 10, 1, 23, 30).getTime())).toBe(mon);
    expect(addDays(next, -7)).toBe(mon);
  });

  it("places events by wall clock on a 23-hour day", () => {
    const sun = new Date(2026, 2, 8).getTime();
    expect(wallHours(new Date(2026, 2, 8, 9, 30).getTime(), sun)).toBe(9.5);
    expect(wallHours(addDays(sun, 1), sun)).toBe(24);
  });
});

inZone("Asia/Kolkata", () => {
  it("keeps whole local days in a half-hour zone", () => {
    const mon = mondayOf(new Date(2026, 11, 16, 13).getTime());
    expect(local(mon)).toBe("2026-12-14 0:00");
    expect(local(weekDays(mon).end)).toBe("2026-12-21 0:00");
  });
});

inZone("Australia/Lord_Howe", () => {
  // Lord Howe moves by 30 minutes (5 Apr and 4 Oct 2026).
  it("handles a half-hour daylight-saving change", () => {
    const mon = mondayOf(new Date(2026, 9, 7).getTime());
    expect(local(mon)).toBe("2026-10-5 0:00");
    const before = mondayOf(new Date(2026, 9, 1).getTime());
    expect(local(addDays(before, 7))).toBe("2026-10-5 0:00");
    expect((addDays(before, 7) - before) / 60_000).toBe(7 * 1440 - 30);
  });
});

inZone("America/New_York", () => {
  it("labels a weather hour that falls in the PC's spring-forward gap as itself", () => {
    // 02:00 doesn't exist in New York on 14 Mar 2027; a local Date moves it to 3 AM.
    expect(hourLabel("2027-03-14T01:00", "en-US")).toBe("1 AM");
    expect(hourLabel("2027-03-14T02:00", "en-US")).toBe("2 AM");
    expect(hourLabel("2027-03-14T03:00", "en-US")).toBe("3 AM");
  });
});
