import { describe, expect, it } from "vitest";
import { convert, homeCurrency, nice, offsetMin, parseClock, parseConvert, wallTime, zoneAnswer, zoneOf, type Rates } from "./convert";

const RATES: Rates = { base: "EUR", date: "2026-12-09", fetched_at: 0, rates: { EUR: 1, USD: 1.2, INR: 100, GBP: 0.8, JPY: 160 } };

describe("units", () => {
  it("converts with a target", () => {
    expect(convert("5 km to mi", null)[0]).toMatchObject({ title: "3.11 mi", sub: "5 km =" });
    expect(convert("10 kg in lbs", null)[0].title).toBe("22.05 lb");
    expect(convert("6 ft in cm", null)[0].title).toBe("182.88 cm");
    expect(convert("1 gb to mib", null)[0].title).toBe("953.67 MiB");
    expect(convert("100 km/h to mph", null)[0].title).toBe("62.14 mph");
    expect(convert("3 cups in ml", null)[0].title).toBe("720 ml");
    expect(convert("5 in to cm", null)[0].title).toBe("12.7 cm");
    expect(convert("90 min to hours", null)[0].title).toBe("1.5 h");
  });
  it("offers metric/imperial when no target", () => {
    expect(convert("5 km", null)[0].title).toBe("3.11 mi");
    expect(convert("70kg", null)[0].title).toBe("154.32 lb");
  });
  it("does temperatures", () => {
    expect(convert("72f", null)[0].title).toBe("22.22 °C");
    expect(convert("100 c to f", null)[0].title).toBe("212 °F");
    expect(convert("0 k in c", null)[0].title).toBe("-273.15 °C");
  });
  it("leaves timers and plain numbers alone", () => {
    expect(convert("5m", null)).toEqual([]);
    expect(convert("25 min", null)).toEqual([]);
    expect(convert("42", null)).toEqual([]);
    expect(convert("tea 5m", null)).toEqual([]);
    expect(convert("5 km to kg", null)).toEqual([]);
    expect(convert("github.com", null)).toEqual([]);
    expect(convert("2 + 2", null)).toEqual([]);
  });
});

describe("money", () => {
  it("converts between currencies", () => {
    expect(convert("100 usd to inr", RATES)[0]).toMatchObject({ title: "₹8,333.33", copy: "8333.33" });
    expect(convert("$20 in eur", RATES)[0].title).toBe("€16.67");
    expect(convert("₹1,500 to usd", RATES)[0].title).toBe("$18.00");
    expect(convert("2 lakh inr to usd", RATES)[0].title).toBe("$2,400.00");
    expect(convert("5k jpy to gbp", RATES)[0].title).toBe("£25.00");
    expect(convert("5m usd to inr", RATES)[0].title).toBe("₹416,666,666.67");
    expect(convert("5m $ to eur", RATES)[0].title).toBe("€4,166,666.67");
  });
  it("keeps m as a unit when it is not a currency multiplier", () => {
    expect(convert("5 m/s to km/h", null)[0].title).toBe("18 km/h");
    expect(convert("5 m² to ft²", null)[0].title).toBe("53.82 ft²");
    expect(convert("5 m to ft", null)[0].title).toBe("16.4 ft");
  });
  it("keeps four decimals when copying values below one", () => {
    const rates: Rates = { ...RATES, rates: { ...RATES.rates, KWD: 0.33 } };
    const [kwd] = convert("1 jpy to kwd", rates);
    expect(kwd.copy).toBe("0.0021");
    expect(kwd.title).toMatch(/^KWD\s0\.0021$/);
  });
  it("uses your currency when none is named", () => {
    const out = convert("$20", RATES, "INR");
    expect(out.map((c) => c.title)).toEqual(["₹1,666.67", "€16.67"]);
  });
  it("needs rates", () => {
    expect(convert("100 usd to inr", null)).toEqual([]);
    expect(parseConvert("100 usd to inr")).toMatchObject({ kind: "money", from: "USD", to: "INR" });
  });
  it("ignores unknown codes", () => {
    expect(convert("100 abc to inr", RATES)).toEqual([]);
  });
  it("guesses the home currency from the locale", () => {
    expect(homeCurrency("en-IN")).toBe("INR");
    expect(homeCurrency("de-DE")).toBe("EUR");
    expect(homeCurrency("en")).toBe("USD");
  });
});

describe("time zones", () => {
  // 10 Dec 2026, 12:00 UTC: no DST anywhere in the north.
  const NOW = Date.UTC(2026, 11, 10, 12, 0);
  it("finds zones", () => {
    expect(zoneOf("tokyo")).toBe("Asia/Tokyo");
    expect(zoneOf("IST")).toBe("Asia/Kolkata");
    expect(zoneOf("san francisco")).toBe("America/Los_Angeles");
    expect(zoneOf("lisbon")).toBe("Europe/Lisbon");
    expect(zoneOf("nowhere")).toBeNull();
  });
  it("knows offsets", () => {
    expect(offsetMin("Asia/Kolkata", NOW)).toBe(330);
    expect(offsetMin("America/New_York", NOW)).toBe(-300);
    expect(wallTime("Europe/London", 17, 0, NOW)).toBe(Date.UTC(2026, 11, 10, 17, 0));
    expect(wallTime("Asia/Kolkata", 9, 30, NOW)).toBe(Date.UTC(2026, 11, 10, 4, 0));
  });
  it("reads clock times", () => {
    expect(parseClock("5pm")).toEqual([17, 0]);
    expect(parseClock("12am")).toEqual([0, 0]);
    expect(parseClock("5:30 pm")).toEqual([17, 30]);
    expect(parseClock("17:45")).toEqual([17, 45]);
    expect(parseClock("5")).toBeNull();
    expect(parseClock("13pm")).toBeNull();
  });
  it("answers time questions", () => {
    expect(zoneAnswer("time in tokyo", NOW)?.title).toMatch(/9:00\sPM/);
    expect(zoneAnswer("tokyo time", NOW)?.title).toMatch(/9:00\sPM/);
    const a = zoneAnswer("5pm london to ist", NOW)!;
    expect(a.title).toMatch(/10:30\sPM IST/);
    expect(a.sub).toMatch(/5:00\sPM London =/);
    expect(zoneAnswer("9am ist in pst", NOW)?.title).toMatch(/7:30\sPM PST \(day before\)/);
    expect(zoneAnswer("11pm nyc to ist", NOW)?.title).toMatch(/9:30\sAM IST \(next day\)/);
  });
  it("title-cases a place after punctuation but not after a diacritic", () => {
    expect(zoneAnswer("time in türkiye", NOW)?.sub).toMatch(/In Türkiye,/);
  });
  it("leaves other things alone", () => {
    expect(zoneAnswer("5pm", NOW)).toBeNull();
    expect(zoneAnswer("tea time", NOW)).toBeNull();
    expect(zoneAnswer("5 km to mi", NOW)).toBeNull();
    expect(zoneAnswer("time", NOW)).toBeNull();
  });
});

describe("nice", () => {
  it("rounds sensibly", () => {
    expect(nice(3.10686)).toBe("3.11");
    expect(nice(12500)).toBe("12,500");
    expect(nice(0.000123456)).toBe("0.000123");
  });
});
