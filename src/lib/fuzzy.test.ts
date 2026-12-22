import { describe, expect, it } from "vitest";
import { dropGuesses, emojiScore, fuzzy, looksLikeDomain } from "./fuzzy";

describe("emojiScore", () => {
  const fire = { label: "fire", tags: ["flame", "hot"] };
  const heart = { label: "heart on fire", tags: ["burn", "love"] };
  const fighter = { label: "firefighter", tags: ["fire", "firetruck"] };
  it("puts the exact emoji first", () => {
    expect(emojiScore(fire, "fire")).toBeGreaterThan(emojiScore(fighter, "fire"));
    expect(emojiScore(fighter, "fire")).toBeGreaterThan(emojiScore(heart, "fire") - 1);
    expect(emojiScore(fire, "fla")).toBeGreaterThan(0);
    expect(emojiScore(fire, "zzz")).toBe(0);
  });
});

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

describe("dropGuesses", () => {
  const web: { title: string; match?: number } = { title: "Search the web" };
  const item = (query: string, title: string): typeof web => ({ title, match: fuzzy(query, title) ?? undefined });

  it("drops scattered letters once something really matches", () => {
    const list = [item("cal", "Calendar"), item("cal", "Pick a colour"), web];
    expect(list[1].match).toBeDefined();
    expect(dropGuesses(list).map((x) => x.title)).toEqual(["Calendar", "Search the web"]);
  });

  it("keeps them when they are all there is", () => {
    const list = [item("vscd", "Visual Studio Code"), web];
    expect(dropGuesses(list)).toEqual(list);
  });
});
