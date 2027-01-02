import { describe, expect, it } from "vitest";
import { askedFor, fuzzyWords, dropGuesses, fuzzy, looksLikeDomain, parseClock, parseTimer } from "./fuzzy";

describe("looksLikeDomain", () => {
  it("opens site names but not file names", () => {
    expect(looksLikeDomain("github.com")).toBe(true);
    expect(looksLikeDomain("news.ycombinator.com/item")).toBe(true);
    expect(looksLikeDomain("tryaru.app")).toBe(true);
    expect(looksLikeDomain("node.js")).toBe(false);
    expect(looksLikeDomain("notes.md")).toBe(false);
    expect(looksLikeDomain("report.pdf")).toBe(false);
    expect(looksLikeDomain("www.example.md")).toBe(true);
    expect(looksLikeDomain("1.5")).toBe(false);
    expect(looksLikeDomain("hello")).toBe(false);
  });
});

describe("fuzzy guesses", () => {
  it.each([
    ["vscd", "Visual Studio Code"],
    ["ytm", "YouTube Music"],
    ["sttngs", "Settings"],
    ["calender", "Calendar"],
    ["setings", "Settings"],
    ["wether", "Weather"],
    ["clipbaord", "Clipboard"],
  ])("%s finds %s", (q, text) => expect(fuzzy(q, text)).not.toBeNull());
  it.each([
    ["wifi", "What's using this file"],
    ["house", "Mouse helpers"],
    ["cal", "Pick a colour"],
    ["tile", "Time"],
  ])("%s doesn't find %s", (q, text) => expect(fuzzy(q, text)).toBeNull());
  it("stays quick on a long snippet", () => {
    // Every word fits the start of the query, so trying each way never ends.
    const text = "to the team that heard the rest at the start ".repeat(40);
    const start = performance.now();
    expect(fuzzy("translate hello", text)).toBeNull();
    expect(fuzzy("thteathtrsz", text)).toBeNull();
    expect(performance.now() - start).toBeLessThan(1000);
  });
  it("ranks a typo under everything else", () => {
    expect(fuzzy("clndr", "Calendar")!).toBeGreaterThan(fuzzy("calender", "Calendar")!);
  });
});

describe("dropGuesses", () => {
  const web: { title: string; match?: number } = { title: "Search the web" };
  const item = (query: string, title: string): typeof web => ({ title, match: fuzzy(query, title) ?? undefined });

  it("drops guesses once something really matches", () => {
    const list = [item("clr", "CLR settings"), item("clr", "Pick a colour"), web];
    expect(list[1].match).toBeDefined();
    expect(dropGuesses(list).map((x) => x.title)).toEqual(["CLR settings", "Search the web"]);
  });

  it("keeps them when they are all there is", () => {
    const list = [item("vscd", "Visual Studio Code"), web];
    expect(dropGuesses(list)).toEqual(list);
  });
});

describe("timers in plain words", () => {
  const cases: [string, number, string][] = [
    ["timer 10", 600, ""],
    ["1h 30", 5400, ""],
    ["set timer 5 min", 300, ""],
    ["set a timer for 5 minutes", 300, ""],
    ["timer for 10 min", 600, ""],
    ["5 minute timer", 300, ""],
    ["5 min tea timer", 300, "tea"],
    ["half an hour", 1800, ""],
    ["remind me in 10 min to call mom", 600, "call mom"],
    ["remind me to stretch in 30 min", 1800, "stretch"],
    ["remind me to put the bins in in half an hour", 1800, "put the bins in"],
    ["wake me in 20m", 1200, ""],
    ["2 min for tea", 120, "tea"],
  ];
  it.each(cases)("%s", (q, secs, label) => expect(parseTimer(q)).toEqual({ secs, label }));
  it.each(["timer", "10", "remind me", "remind me to stretch", "1.5 hours in minutes", "in 2026"])("not a timer: %s", (q) => expect(parseTimer(q)).toBeNull());
});

describe("clock-time reminders", () => {
  const now = new Date(2027, 0, 1, 10, 0).getTime();

  it.each([
    ["remind me at 5pm", new Date(2027, 0, 1, 17, 0).getTime(), ""],
    ["remind me at 5:30 pm", new Date(2027, 0, 1, 17, 30).getTime(), ""],
    ["remind me at 17:30", new Date(2027, 0, 1, 17, 30).getTime(), ""],
    ["remind me at noon", new Date(2027, 0, 1, 12, 0).getTime(), ""],
    ["remind me at midnight", new Date(2027, 0, 2, 0, 0).getTime(), ""],
    ["remind me tomorrow at 9am", new Date(2027, 0, 2, 9, 0).getTime(), ""],
    ["remind me today at 5pm", new Date(2027, 0, 1, 17, 0).getTime(), ""],
  ])("parses %s", (query, at, label) => {
    expect(parseClock(query, now)).toEqual({ at, label });
  });

  it("supports reminder labels before the clock time", () => {
    expect(parseTimer("remind me to call mom at 5pm", now)).toEqual({
      secs: 7 * 60 * 60,
      label: "call mom",
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it("supports tomorrow after the label or clock time", () => {
    const tomorrowAtFive = new Date(2027, 0, 2, 17, 0).getTime();

    expect(parseTimer("remind me to call mom tomorrow at 5pm", now)).toEqual({
      secs: 31 * 60 * 60,
      label: "call mom",
      at: tomorrowAtFive,
    });
    expect(parseTimer("remind me at 5pm tomorrow", now)).toEqual({
      secs: 31 * 60 * 60,
      label: "",
      at: tomorrowAtFive,
    });
  });

  it.each([
    "remind me on 5 feb at 5pm",
    "remind me on 12 march at 5pm",
  ])("rejects unsupported month dates: %s", (query) => {
    expect(parseTimer(query, now)).toBeNull();
  });

  it.each([
    ["remind me to turn on monitor at 5pm", "turn on monitor"],
    ["remind me to sign on marketing doc at 5pm", "sign on marketing doc"],
  ])("does not mistake label words for dates: %s", (query, label) => {
    expect(parseTimer(query, now)).toEqual({
      secs: 7 * 60 * 60,
      label,
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it("removes the at prefix without removing it from the reminder label", () => {
    expect(parseTimer("remind me to look at this at 5pm", now)).toEqual({
      secs: 7 * 60 * 60,
      label: "look at this",
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it("supports reminder labels after the clock time", () => {
    expect(parseTimer("remind me at 17:30 to leave", now)).toEqual({
      secs: 7 * 60 * 60 + 30 * 60,
      label: "leave",
      at: new Date(2027, 0, 1, 17, 30).getTime(),
    });
  });

  it("supports a reminder label after tomorrow's clock time", () => {
    expect(parseTimer("remind me tomorrow at 9am to send the invoice", now)).toEqual({
      secs: 23 * 60 * 60,
      label: "send the invoice",
      at: new Date(2027, 0, 2, 9, 0).getTime(),
    });
  });

  it("moves a past clock time to tomorrow", () => {
    expect(parseClock("remind me at 9am", now)).toEqual({
      at: new Date(2027, 0, 2, 9, 0).getTime(),
      label: "",
    });
  });

  it("keeps a future clock time today", () => {
    expect(parseClock("remind me at 5pm", now)).toEqual({
      at: new Date(2027, 0, 1, 17, 0).getTime(),
      label: "",
    });
  });

  it("handles 12 AM and 12 PM correctly", () => {
    expect(parseClock("remind me at 12am", now)).toEqual({
      at: new Date(2027, 0, 2, 0, 0).getTime(),
      label: "",
    });

    expect(parseClock("remind me at 12pm", now)).toEqual({
      at: new Date(2027, 0, 1, 12, 0).getTime(),
      label: "",
    });
  });

  it("supports alarm clock syntax", () => {
    expect(parseTimer("alarm 06:45", now)).toEqual({
      secs: 20 * 60 * 60 + 45 * 60,
      label: "",
      at: new Date(2027, 0, 2, 6, 45).getTime(),
    });
  });

  it("supports tomorrow at a clock time without a reminder prefix", () => {
    expect(parseTimer("tomorrow at 9am", now)).toEqual({
      secs: 23 * 60 * 60,
      label: "",
      at: new Date(2027, 0, 2, 9, 0).getTime(),
    });
  });

  it("supports reminders more than 24 hours away", () => {
    expect(parseTimer("remind me tomorrow at 5pm", now)).toEqual({
      secs: 31 * 60 * 60,
      label: "",
      at: new Date(2027, 0, 2, 17, 0).getTime(),
    });
  });

  it("uses the clock time after at, not a time in the reminder label", () => {
    expect(parseTimer("remind me to read 5:30 notes at 6pm", now)).toEqual({
      secs: 8 * 60 * 60,
      label: "read 5:30 notes",
      at: new Date(2027, 0, 1, 18, 0).getTime(),
    });
  });

  it.each([
    "remind me on friday at 5pm",
    "remind me on fri at 5pm",
    "remind me next week at 5pm",
    "remind me on 5 jan at 5pm",
    "remind me friday at 5pm",
    "remind me to call mom friday at 5pm",
    "remind me next friday at 5pm",
    "remind me on the 5th at 5pm",
    "remind me on 5th jan at 5pm",
    "remind me in 2 days at 5pm",
    "remind me every day at 5pm",
    "remind me day after tomorrow at 5pm",
  ])("leaves unsupported date reminders unparsed: %s", (query) => {
    expect(parseTimer(query, now)).toBeNull();
  });

  it("keeps a weekday word in the reminder label", () => {
    expect(parseTimer("remind me to pay the friday bill at 5pm", now)).toEqual({
      secs: 7 * 60 * 60,
      label: "pay the friday bill",
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it("consumes the final period in p.m.", () => {
    expect(parseTimer("remind me at 5 p.m.", now)).toEqual({
      secs: 7 * 60 * 60,
      label: "",
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it.each([
    "remind me at 25:00",
    "remind me at 5:75pm",
    "remind me at 13pm",
    "remind me at 0am",
    "remind me at 5",
  ])("rejects invalid or ambiguous clock time: %s", (query) => {
    expect(parseTimer(query, now)).toBeNull();
  });

  it("converts clock reminders into timer durations", () => {
    expect(parseTimer("remind me at 5pm", now)).toEqual({
      secs: 7 * 60 * 60,
      label: "",
      at: new Date(2027, 0, 1, 17, 0).getTime(),
    });
  });

  it("handles a daylight-saving transition using local clock time", () => {
    const beforeDST = new Date(2027, 2, 14, 1, 30).getTime();
    const expected = new Date(2027, 2, 14, 3, 30).getTime();

    const result = parseTimer("remind me at 3:30am", beforeDST);

    expect(result).toEqual({
      secs: Math.ceil((expected - beforeDST) / 1000),
      label: "",
      at: expected,
    });
  });

  it("uses the next occurrence of an ambiguous clock time during fall-back", () => {
    const originalTimezone = process.env.TZ;
    process.env.TZ = "America/New_York";

    try {
      const now = Date.parse("2027-11-07T06:30:00Z");
      const expected = Date.parse("2027-11-07T06:45:00Z");

      expect(parseClock("remind me at 1:45am", now)).toEqual({
        at: expected,
        label: "",
      });
      expect(parseClock("remind me today at 1:45am", now)).toEqual({
        at: expected,
        label: "",
      });
    } finally {
      if (originalTimezone == null) delete process.env.TZ;
      else process.env.TZ = originalTimezone;
    }
  });

  it("keeps a tomorrow reminder under the timer limit across fall-back", () => {
    const originalTimezone = process.env.TZ;
    process.env.TZ = "America/New_York";

    try {
      const now = Date.parse("2027-11-06T00:00:00-04:00");
      const at = Date.parse("2027-11-07T23:59:00-05:00");

      expect(parseTimer("remind me tomorrow at 11:59pm", now)).toEqual({
        secs: 48 * 60 * 60 + 59 * 60,
        label: "",
        at,
      });
    } finally {
      if (originalTimezone == null) delete process.env.TZ;
      else process.env.TZ = originalTimezone;
    }
  });

  it("keeps duration reminders from interpreting clock times in their labels", () => {
    expect(parseTimer("remind me in 10 min to join the 5pm call", now)).toEqual({
      secs: 10 * 60,
      label: "join the 5pm call",
    });
    expect(parseTimer("remind me to prep for the 3pm meeting in 20 min", now)).toEqual({
      secs: 20 * 60,
      label: "prep for the 3pm meeting",
    });
  });

  it("normalizes long runs of spaces before attempting clock parsing", () => {
    const query = `remind me to ${" ".repeat(3000)}x`;
    const start = performance.now();

    expect(parseClock(query, now)).toBeNull();
    expect(performance.now() - start).toBeLessThan(1000);
  });
});

describe("askedFor", () => {
  it.each([
    ["open mail", "mail"],
    ["Show me my calendar", "calendar"],
    ["go to the money page", "money"],
    ["notes panel", "notes"],
    ["launch visual studio code", "visual studio code"],
    ["openai", "openai"],
    ["open", "open"],
    ["mail", "mail"],
  ])("%s asks for %s", (text, name) => expect(askedFor(text)).toBe(name));
});

describe("fuzzyWords", () => {
  const mic = ["Mute microphone", "mic", "mic off"];
  it("takes words in any order", () => {
    expect(fuzzyWords("mic mute", mic)).toBe(420);
    expect(fuzzyWords("mute mic", mic)).toBeGreaterThan(420);
    expect(fuzzyWords("mic volume", mic)).toBeNull();
  });
});

it("does not shorten a timer past the one-day limit", () => {
  expect(parseTimer("timer 23h 90m")).toBeNull();
  expect(parseTimer("timer 23h 60m")).toEqual({ secs: 86400, label: "" });
});
