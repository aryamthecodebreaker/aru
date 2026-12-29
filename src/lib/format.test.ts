import { describe, expect, it } from "vitest";
import { bytes, clock, count, dayLong, dayMonthShort, dayShort, duration, hourLabel, initials, isoDay, isUrl, mailDate, money, moneyShort, monthYear, pct, plural, relative, stopwatch, tempC, textMeta, time, weekdayLong, weekdayNarrow, weekdayShort, windSpeed } from "./format";

describe("hourLabel", () => {
  it("follows the 12- or 24-hour style of the locale, reading the wall-clock hour", () => {
    expect(hourLabel("2026-12-03T14:00", "en-US")).toBe("2 PM");
    expect(hourLabel("2026-12-03T09:00", "en-US")).toBe("9 AM");
    expect(hourLabel("2026-12-03T14:00", "en-GB")).toBe("14");
  });
});

describe("money", () => {
  it("formats rupees with Indian grouping", () => {
    expect(money(125000, "INR")).toBe("₹1,250");
    expect(money(12345678, "INR")).toBe("₹1,23,456.78");
    expect(money(-50000, "INR")).toBe("−₹500");
    expect(money(50000, "INR", { sign: true })).toBe("+₹500");
  });
  it("keeps cents for dollars", () => {
    expect(money(1250, "USD")).toBe("$12.50");
    expect(money(2000, "XYZ")).toBe("XYZ 20");
  });
  it("shortens big amounts", () => {
    expect(moneyShort(12_50_000_00, "INR")).toBe("₹12.5L");
    expect(moneyShort(4_500_000, "INR")).toBe("₹45K");
    expect(moneyShort(340_000, "USD")).toBe("$3.4K");
    expect(moneyShort(99_900, "INR")).toBe("₹999");
  });
});

describe("numbers and time", () => {
  it("bytes and counts", () => {
    expect(bytes(512)).toBe("512 B");
    expect(bytes(706.8453269216842)).toBe("707 B");
    expect(bytes(1536)).toBe("1.5 KB");
    expect(bytes(5 * 1024 ** 3)).toBe("5.0 GB");
    expect(count(2_400_000)).toBe("2.4M");
    expect(count(15_300)).toBe("15.3K");
    expect(count(950)).toBe("950");
  });
  it("carries rounded compact values into the next unit", () => {
    expect(moneyShort(99_999_900, "USD")).toBe("$1M");
    expect(moneyShort(-99_999_900, "USD")).toBe("−$1M");
    expect(moneyShort(9_996_000, "INR")).toBe("₹1L");
    expect(moneyShort(999_999_900, "INR")).toBe("₹1Cr");
    expect(moneyShort(9_940_000, "INR")).toBe("₹99.4K");
    expect(count(999_960)).toBe("1M");
    expect(count(999_999_999)).toBe("1B");
    expect(count(999_400)).toBe("999K");
    expect(bytes(1023.9)).toBe("1 KB");
    expect(bytes(1048575)).toBe("1 MB");
    expect(bytes(1023.4)).toBe("1023 B");
  });
  it("shows \"--\" for a missing reading, like the rest of Aru, and covers trillions and email names", () => {
    expect(bytes(NaN)).toBe("--");
    expect(pct(NaN)).toBe("--");
    expect(count(NaN)).toBe("--");
    expect(count(2.5e12)).toBe("2.5T");
    expect(count(1e15)).toBe("1000T");
    expect(initials("x@y.com")).toBe("X");
    expect(initials("Jane Doe <jane@x.com>")).toBe("JD");
  });
  it("durations and clocks", () => {
    expect(duration(7500)).toBe("2h 05m");
    expect(duration(161 * 3600 + 43 * 60)).toBe("6d 17h");
    expect(duration(840)).toBe("14m");
    expect(duration(40)).toBe("40s");
    expect(clock(25 * 60_000)).toBe("25:00");
    expect(clock(3_723_000)).toBe("1:02:03");
    expect(clock(-5)).toBe("0:00");
  });
  it("shows completed seconds and tenths on the stopwatch", () => {
    expect([250, 999, 1000].map(stopwatch)).toEqual(["0:00.2", "0:00.9", "0:01.0"]);
    expect(clock(250)).toBe("0:01");
  });
  it("relative times", () => {
    const now = new Date(2026, 11, 3, 12, 0).getTime();
    expect(relative(now + 12 * 60_000, now)).toBe("in 12m");
    expect(relative(now - 3 * 3_600_000, now)).toBe("3h ago");
    expect(relative(now + 10_000, now)).toBe("now");
    expect(relative(new Date(2026, 11, 2, 9).getTime() - 86_400_000 * 0, now)).toBe("yesterday");
    expect(relative(new Date(2026, 10, 20).getTime(), now)).toBe("20 Nov");
  });
  it("mail dates", () => {
    const now = new Date(2026, 11, 3, 18, 0).getTime();
    expect(mailDate(new Date(2026, 11, 1, 9).getTime(), now)).toBe("Tue");
    expect(mailDate(new Date(2026, 11, 2, 9).getTime(), now)).toBe(time(new Date(2026, 11, 2, 9).getTime()));
    expect(mailDate(new Date(2025, 0, 5).getTime(), now)).toBe("5 Jan 2025");
  });
  it("mail dates in the future are not weekdays", () => {
    const now = new Date(2026, 11, 3, 18, 0).getTime();
    expect(mailDate(now + 3 * 86_400_000, now)).toBe("6 Dec");
    expect(mailDate(now + 365 * 86_400_000, now)).toBe("3 Dec 2027");
  });
  it("iso day is local", () => {
    expect(isoDay(new Date(2026, 0, 9, 23, 59).getTime())).toBe("2026-01-09");
  });
  it("shared date formatters", () => {
    const d = new Date(2026, 11, 3, 12, 0); // Thu, 3 Dec 2026
    const ms = d.getTime();
    expect(weekdayShort(ms)).toBe("Thu");
    expect(weekdayLong(ms)).toBe("Thursday");
    expect(weekdayNarrow(ms)).toBe("T");
    expect(dayMonthShort(ms)).toBe("3 Dec");
    expect(dayMonthShort(ms, true)).toBe("3 Dec 2026");
    expect(dayShort(ms)).toBe("Thu 3 Dec");
    expect(dayLong(ms)).toBe("Thursday 3 December");
    expect(dayLong(ms, "short")).toBe("Thursday 3 Dec");
    expect(monthYear(d)).toBe("December 2026");
  });
});

describe("text", () => {
  it("initials", () => {
    expect(initials("Google Play")).toBe("GP");
    expect(initials("razorpay")).toBe("R");
    expect(initials("  ")).toBe("?");
  });
  it("temperature units", () => {
    expect(tempC(24.4, "C")).toBe("24°");
    expect(tempC(0, "F")).toBe("32°");
  });
  it("plurals", () => {
    expect(plural(1, "app")).toBe("1 app");
    expect(plural(0, "app")).toBe("0 apps");
    expect(plural(2, "story", "stories")).toBe("2 stories");
  });
  it("wind speed units", () => {
    expect(windSpeed(16, "C")).toBe("16 km/h");
    expect(windSpeed(16, "F")).toBe("10 mph");
  });
  it("clipboard meta and links", () => {
    expect(textMeta("hello there  world")).toEqual({ words: 3, chars: 18 });
    expect(textMeta("")).toEqual({ words: 0, chars: 0 });
    // Scripts without spaces segment into words, not one blob.
    expect(textMeta("日本語テキスト")).toEqual({ words: 2, chars: 7 });
    expect(textMeta("中文文本测试")).toEqual({ words: 3, chars: 6 });
    expect(textMeta("สวัสดีชาวโลก").words).toBeGreaterThan(1);
    // Emoji are characters, not words, and count once each.
    expect(textMeta("😀😀")).toEqual({ words: 0, chars: 2 });
    expect(isUrl("https://x.com/a?b=1")).toBe(true);
    expect(isUrl("see https://x.com")).toBe(false);
  });
});

describe("initials of rare letters", () => {
  it("keeps the whole letter", () => {
    expect(initials("𐐨 Smith")).toBe("𐐀S");
  });
});
