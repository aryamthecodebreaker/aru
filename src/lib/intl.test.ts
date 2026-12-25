import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dateText, numberText } from "./intl";
import { dayShort, mailDate, money, time } from "./format";
import { offsetAt, timeIn } from "./worldclock";

const TZ = process.env.TZ;
const setZone = (z?: string) => {
  if (z == null) delete process.env.TZ;
  else process.env.TZ = z;
};

/** How many formatters `run` makes: by hand, or inside a toLocale… call. */
function made(run: () => void): number {
  let n = 0;
  const spies = [
    ...(["DateTimeFormat", "NumberFormat"] as const).map((k) => {
      const Real = Intl[k] as unknown as new (...a: unknown[]) => object;
      return vi.spyOn(Intl, k as "DateTimeFormat").mockImplementation(function (...a: unknown[]) {
        n++;
        return new Real(...a) as Intl.DateTimeFormat;
      } as never);
    }),
    ...(["toLocaleString", "toLocaleDateString", "toLocaleTimeString"] as const).map((k) => {
      const real = Date.prototype[k] as (...a: unknown[]) => string;
      return vi.spyOn(Date.prototype, k).mockImplementation(function (this: Date, ...a: unknown[]) {
        n++;
        return real.apply(this, a);
      });
    }),
  ];
  const realNum = Number.prototype.toLocaleString as (...a: unknown[]) => string;
  spies.push(
    vi.spyOn(Number.prototype, "toLocaleString").mockImplementation(function (this: number, ...a: unknown[]) {
      n++;
      return realNum.apply(this, a);
    }) as never,
  );
  try {
    run();
  } finally {
    spies.forEach((s) => s.mockRestore());
  }
  return n;
}

describe("kept formatters", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    // Later than any other test, so nothing kept before counts here.
    vi.setSystemTime(new Date("2031-06-15T12:00:00Z"));
  });
  afterEach(() => {
    vi.useRealTimers();
    setZone(TZ);
  });

  it("a list of 500 rows makes a handful, not one per row", () => {
    const now = Date.now();
    const n = made(() => {
      for (let i = 0; i < 500; i++) {
        mailDate(now - i * 3 * 3_600_000, now);
        money(1000 + i * 37, "INR");
        offsetAt("Asia/Tokyo", now + i);
      }
    });
    // Time, weekday, day and month, the same with a year, whole and part amounts, one zone.
    expect(n).toBeGreaterThan(0);
    expect(n).toBeLessThanOrEqual(7);
  });

  it("a new time zone shows at once", () => {
    const at = Date.UTC(2031, 0, 15, 12, 0);
    const old = () => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
    setZone("Asia/Kolkata");
    const there = time(at);
    expect(there).toBe(old());
    setZone("America/New_York");
    expect(time(at)).toBe(old());
    expect(time(at)).not.toBe(there);
  });

  it("zones that agree now but not on the date shown are right within a minute", () => {
    // Both UTC-7 in June; in January only Los Angeles moves to UTC-8.
    const at = Date.UTC(2031, 0, 15, 12, 0);
    setZone("America/Los_Angeles");
    time(at);
    setZone("America/Phoenix");
    vi.advanceTimersByTime(60_000);
    expect(time(at)).toBe(new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" }));
  });

  it("starts afresh every minute, and when the clock is set back, so a 12 or 24-hour change shows", () => {
    const at = Date.now();
    const again = () => made(() => time(at));
    time(at);
    vi.advanceTimersByTime(59_999);
    expect(again()).toBe(0);
    vi.advanceTimersByTime(1);
    expect(again()).toBe(1);
    expect(again()).toBe(0);
    vi.setSystemTime(at - 3_600_000);
    expect(again()).toBe(1);
  });

  it("never keeps more than 500", () => {
    const fill = (from: number, n: number) => {
      for (let i = from; i < from + n; i++) dateText(new Date(0), `en-x-${String(i).padStart(4, "0")}`, { month: "long" });
    };
    fill(0, 500);
    expect(made(() => fill(499, 1))).toBe(1);
    expect(made(() => fill(499, 1))).toBe(0);
  });

  it("says the same as toLocaleString for odd input", () => {
    const o = { weekday: "short", day: "numeric", month: "short" } as const;
    for (const ms of [NaN, Infinity, 8.64e15, -8.64e15, 9e15, -1, 0]) expect(dayShort(ms)).toBe(new Date(ms).toLocaleDateString("en-GB", o));
    for (const n of [NaN, Infinity, -0, 1e21, 0.005]) expect(numberText(n, "en-IN", { maximumFractionDigits: 2 })).toBe(n.toLocaleString("en-IN", { maximumFractionDigits: 2 }));
    expect(() => timeIn("Not/AZone", 0)).toThrow(RangeError);
    // Each set of options has its own formatter.
    expect(timeIn("UTC", 0, true)).not.toBe(timeIn("UTC", 0, false));
    expect(dateText(new Date(0), "de-DE", { month: "long", timeZone: "UTC" })).toBe("Januar");
    expect(dateText(new Date(0), "en-GB", { month: "long", timeZone: "UTC" })).toBe("January");
  });
});
