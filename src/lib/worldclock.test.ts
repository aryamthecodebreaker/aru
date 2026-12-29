import { describe, expect, it } from "vitest";
import { zoneAnswer } from "./convert";
import { atWallTime, countryZone, dayWord, diffLabel, offsetAt, partOfDay, placeOfZone, searchPlaces, shareText, TOP_PLACES, wallClock } from "./worldclock";

// Fri 18 Dec 2026, 4:35 PM in India (11:05 UTC).
const T = Date.UTC(2026, 11, 18, 11, 5);

describe("world clock", () => {
  it("knows countries by everyday names", () => {
    expect(countryZone("america")).toBe("America/New_York");
    expect(countryZone("USA")).toBe("America/New_York");
    expect(countryZone("uk")).toBe("Europe/London");
    expect(countryZone("Bharat")).toBe("Asia/Kolkata");
    expect(countryZone("España")).toBe("Europe/Madrid");
    expect(countryZone("espana")).toBe("Europe/Madrid");
    expect(countryZone("narnia")).toBeNull();
  });

  it("offers every zone of a big country", () => {
    const us = searchPlaces("america").map((p) => p.city);
    expect(us.slice(0, 5)).toEqual(["New York", "Chicago", "Denver", "Phoenix", "Los Angeles"]);
    expect(searchPlaces("bra")[0].name).toBe("Brazil");
    expect(searchPlaces("paris")[0]).toMatchObject({ name: "France", city: "Paris" });
    expect(searchPlaces("sao")[0].city).toBe("São Paulo");
    expect(searchPlaces("España")[0]).toMatchObject({ name: "Spain", city: "Madrid" });
    expect(searchPlaces("espana")[0]).toMatchObject({ name: "Spain", city: "Madrid" });
    expect(searchPlaces("")).toEqual([]);
  });

  it("finds any city the OS has a zone for", () => {
    expect(searchPlaces("reykjavik")[0].zone).toBe("Atlantic/Reykjavik");
  });

  it("names old zone ids the modern way", () => {
    expect(placeOfZone("Asia/Calcutta")).toEqual({ zone: "Asia/Kolkata", name: "India", city: "New Delhi" });
  });

  it("converts India's 4:35 PM", () => {
    expect(offsetAt("Asia/Kolkata", T)).toBe(330);
    expect(wallClock("Asia/Kolkata", T)).toEqual({ h: 16, m: 35 });
    expect(wallClock("America/New_York", T)).toEqual({ h: 6, m: 5 });
    expect(wallClock("Australia/Sydney", T)).toEqual({ h: 22, m: 5 });
    expect(dayWord(T, "Asia/Kolkata", "America/New_York")).toBe("Today");
    const late = atWallTime("Asia/Kolkata", 23, 0, T);
    expect(dayWord(late, "Asia/Kolkata", "Asia/Tokyo")).toBe("Tomorrow");
    expect(dayWord(atWallTime("Asia/Kolkata", 2, 0, T), "Asia/Kolkata", "America/Los_Angeles")).toBe("Yesterday");
  });

  it("labels differences and hours", () => {
    expect(diffLabel(0)).toBe("Same time");
    expect(diffLabel(-630)).toBe("−10h 30m");
    expect(diffLabel(330)).toBe("+5h 30m");
    expect(diffLabel(45)).toBe("+45m");
    expect(partOfDay(3)).toBe("night");
    expect(partOfDay(10)).toBe("work");
  });

  it("copies a readable list", () => {
    const text = shareText({ zone: "Asia/Kolkata", name: "India", city: "New Delhi" }, TOP_PLACES.slice(0, 2), T);
    expect(text.split("\n")).toHaveLength(3);
    expect(text).toContain("United States · New York");
  });

  it("starts with ten countries' clocks", () => {
    expect(TOP_PLACES).toHaveLength(10);
  });
});

describe("command bar times between countries", () => {
  it("answers 'india to usa' with the time now", () => {
    const a = zoneAnswer("india to usa", T)!;
    expect(a.copy).toMatch(/6:05/);
    expect(a.title).toMatch(/USA/);
    expect(a.sub).toMatch(/4:35.*India.*10h 30m behind/);
  });
  it("converts a time from one country to another", () => {
    expect(zoneAnswer("4:35 pm india to america", T)!.copy).toMatch(/6:05/);
    expect(zoneAnswer("time in japan", T)!.copy).toMatch(/8:05/);
  });
  it("leaves money and units alone", () => {
    expect(zoneAnswer("usd to inr", T)).toBeNull();
    expect(zoneAnswer("km to mi", T)).toBeNull();
  });
});

describe("the far sides of the date line", () => {
  const at = Date.UTC(2024, 0, 1, 10, 30);
  it("can be two days apart", () => {
    expect(dayWord(at, "Pacific/Pago_Pago", "Pacific/Kiritimati")).toBe("In 2 days");
    expect(dayWord(at, "Pacific/Kiritimati", "Pacific/Pago_Pago")).toBe("2 days ago");
  });
  it("names the city the time was given in", () => {
    const us = (zone: string, city: string) => ({ zone, name: "United States", city });
    expect(shareText(us("America/Los_Angeles", "Los Angeles"), [us("America/New_York", "New York")], at).split("\n")[0]).toContain("United States · Los Angeles");
  });
});

it("copies the home clock once when it is also saved", () => {
  const [from, home] = TOP_PLACES;
  expect(shareText(from, [home, home, from], T).split("\n")).toHaveLength(2);
});
