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
  it("pluralises word units unless the number is 1", () => {
    expect(convert("2 weeks in days", null)[0]).toMatchObject({ title: "14 days", sub: "2 weeks =" });
    expect(convert("1 week in days", null)[0]).toMatchObject({ title: "7 days", sub: "1 week =" });
    expect(convert("1 day to h", null)[0]).toMatchObject({ title: "24 h", sub: "1 day =" });
    expect(convert("5 acres", null)[0]).toMatchObject({ sub: "5 acres =" });
    expect(convert("3 cups to ml", null)[0]).toMatchObject({ title: "720 ml", sub: "3 cups =" });
    expect(convert("1 year to days", null)[0].title).toBe("365.25 days");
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
  it("reads pound and pounds as money when a currency is on the right", () => {
    expect(convert("20 pounds to usd", RATES)[0]).toMatchObject({ title: "$30.00", sub: "£20.00 =" });
    expect(convert("20 pound in inr", RATES)[0].title).toBe("₹2,500.00");
    expect(convert("5 pounds to kg", null)[0].title).toBe("2.27 kg");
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
  it("finds accented and older city names", () => {
    expect(zoneOf("são paulo")).toBe("America/Sao_Paulo");
    expect(zoneOf("kathmandu")).toBe("Asia/Kathmandu");
    expect(zoneOf("hanoi")).toBe("Asia/Ho_Chi_Minh");
    expect(zoneOf("hawaii")).toBe("Pacific/Honolulu");
    expect(zoneAnswer("3pm in são paulo", NOW)?.title).toMatch(/Sao Paulo/);
    expect(zoneAnswer("5pm zürich", NOW)?.sub).toMatch(/Zurich/);
    expect(zoneAnswer("bogotá to são paulo", NOW)?.title).toMatch(/Sao Paulo/);
  });
  it("shows city names in title case, abbreviations in capitals", () => {
    expect(zoneAnswer("3pm in pune", NOW)?.title).toMatch(/\bPune\b/);
    expect(zoneAnswer("3pm in ist", NOW)?.title).toMatch(/\bIST\b/);
    expect(zoneAnswer("9am uk to ny", NOW)?.sub).toMatch(/\bUK\b/);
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
  it("answers time-zone questions ending in time", () => {
    expect(zoneAnswer("5pm london time", NOW)).not.toBeNull();
    expect(zoneAnswer("5pm london time", NOW)).toEqual(zoneAnswer("5pm london", NOW));
    expect(zoneAnswer("17:30 new york time", NOW)).not.toBeNull();
    expect(zoneAnswer("17:30 new york time", NOW)).toEqual(zoneAnswer("17:30 new york", NOW));
    expect(zoneAnswer("ist to pst time", NOW)).not.toBeNull();
    expect(zoneAnswer("ist to pst time", NOW)).toEqual(zoneAnswer("ist to pst", NOW));
    expect(zoneAnswer("india to usa time", NOW)).not.toBeNull();
    expect(zoneAnswer("india to usa time", NOW)).toEqual(zoneAnswer("india to usa", NOW));
    expect(zoneAnswer("5pm london to ist time", NOW)).toEqual(zoneAnswer("5pm london to ist", NOW));
    expect(zoneAnswer("5pm london time to ist", NOW)).toEqual(zoneAnswer("5pm london to ist", NOW));
    expect(zoneAnswer("5pm london time to ist time", NOW)).toEqual(zoneAnswer("5pm london to ist", NOW));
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

describe("the ways people ask", () => {
  const rates = { base: "EUR", date: "2026-12-22", fetched_at: 0, rates: { EUR: 1, USD: 1.1, INR: 95, GBP: 0.85 } };
  const title = (q: string) => convert(q, rates, "INR")[0]?.title;
  it.each([
    ["5 ft 11 in cm", "180.34 cm"],
    ["5'11\" in cm", "180.34 cm"],
    ["5'11", "180.34 cm"],
    ["5 feet 11 inches to m", "1.8 m"],
    ["6 lb 4 oz in kg", "2.83 kg"],
    ["180 cm in ft", "5.91 ft (5 ft 11 in)"],
    ["3 m to ft", "9.84 ft (9 ft 10 in)"],
    ["150 lbs kg", "68.04 kg"],
    ["how many cm in an inch", "2.54 cm"],
    ["how many ml in 3 cups?", "720 ml"],
    ["convert 10 km to miles", "6.21 mi"],
    ["usd to inr", "₹86.36"],
    ["usd inr", "₹86.36"],
  ])("%s", (q, want) => expect(title(q)).toBe(want));
  it("shows the amount as it was said", () => expect(convert("5'11", rates)[0].sub).toBe("5 ft 11 in ="));
  it.each(["the cat", "5 ft 13 in", "how many people in india", "cat dog", "5 km kg", "new york"])("leaves alone: %s", (q) => expect(convert(q, rates)).toEqual([]));
  it("doesn't take words for money before the rates load", () => expect(parseConvert("the end", null)).toBeNull());
});

describe("answers at the edges", () => {
  const flat: Rates = { base: "USD", date: "", fetched_at: 0, rates: { USD: 1, EUR: 1, IDR: 16_500 } };

  it("writes tiny amounts out and refuses endless ones", () => {
    expect(convert("1 bit to TB", null)[0]).toMatchObject({ title: "1.25e-13 TB", copy: "1.25e-13" });
    expect(convert("1e308 km to m", null)).toEqual([]);
    expect(convert("1e306 million USD to EUR", flat)).toEqual([]);
  });

  it("tells a calorie from a kilocalorie", () => {
    expect(convert("1 cal to kJ", null)[0].copy).toBe("0.00418");
    expect(convert("1 Cal to kJ", null)[0].copy).toBe("4.18");
    expect(convert("200 calories to kJ", null)[0].copy).toBe("836.8");
  });

  it("knows only its own words", () => {
    expect(zoneAnswer("time in constructor", 1704067200000)).toBeNull();
    expect(convert("1 C to constructor", null)).toEqual([]);
  });

  it("copies the cents it shows", () => {
    expect(convert("1.005 USD to EUR", flat)[0]).toMatchObject({ title: "€1.01", copy: "1.01" });
    const [tiny] = convert("0.01 IDR to USD", flat);
    expect(tiny).toMatchObject({ title: "$0.000000606", copy: "0.000000606" });
  });

  it("says when the clocks skip the time asked for", () => {
    const at = Date.UTC(2024, 2, 10, 12);
    expect(zoneAnswer("2:30am new york to london", at)?.sub).toMatch(/^The clocks skip 2:30\sAM New York that day\. 3:30\sAM =$/);
    expect(zoneAnswer("3:30am new york to london", at)?.sub).toMatch(/^3:30\sAM New York =$/);
  });

  it("thinks in euros in Bulgaria", () => {
    expect(homeCurrency("bg-BG")).toBe("EUR");
  });
});
