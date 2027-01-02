import { describe, expect, it } from "vitest";
import { askedFor, fuzzyWords, dropGuesses, fuzzy, looksLikeDomain, parseTimer } from "./fuzzy";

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
    ["remind me call mom in 10 min", 600, "call mom"],
    ["remind me stretch in 10 min", 600, "stretch"],
    ["remind me about the meeting in 10 min", 600, "the meeting"],
    ["remind me in 10 min to check in on mom", 600, "check in on mom"],
    ["remind me in half an hour", 1800, ""],
    ["wake me in 20m", 1200, ""],
    ["wake me up in 20m", 1200, ""],
    ["2 min for tea", 120, "tea"],
  ];
  it.each(cases)("%s", (q, secs, label) => expect(parseTimer(q)).toEqual({ secs, label }));
  it.each(["timer", "10", "remind me", "remind me to stretch", "remind me call mom", "remind me in the evening", "1.5 hours in minutes", "in 2026"])("not a timer: %s", (q) => expect(parseTimer(q)).toBeNull());

  it("stays fast with a long run of spaces", () => {
    const start = performance.now();
    expect(parseTimer("remind me " + " ".repeat(3000) + "x")).toBeNull();
    expect(performance.now() - start).toBeLessThan(500);
    expect(parseTimer("remind  me   to  stretch   in  30   min")).toEqual({ secs: 1800, label: "stretch" });
  });
});

describe("a duration or a length to convert", () => {
  it.each(["100 m to ft", "5 m to km", "400 m in yards", "20 s in ms", "2h into days"])("not a timer: %s", (q) => expect(parseTimer(q)).toBeNull());
  it.each<[string, number, string]>([
    ["5 m to boil eggs", 300, "boil eggs"],
    ["10m in oven", 600, "in oven"],
    ["timer 5 m to c", 300, "c"],
  ])("a timer: %s", (q, secs, label) => expect(parseTimer(q)).toEqual({ secs, label }));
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
