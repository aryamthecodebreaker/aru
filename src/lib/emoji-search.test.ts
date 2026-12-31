import { describe, expect, it } from "vitest";
import raw from "emojibase-data/en/compact.json";
import names from "emojibase-data/en/shortcodes/github.json";
import more from "./emoji-more.json";
import { assemble } from "./emoji";
import { searchEmoji } from "./emoji-search";

const list = assemble(raw, names, more as never);
const find = (q: string, n = 8) => searchEmoji(list, q).slice(0, n).map((e) => e.unicode);

describe("emoji search", () => {
  it("puts the exact emoji first", () => {
    expect(find("fire", 1)).toEqual(["🔥"]);
    expect(find("cat", 1)).toEqual(["🐈️"]);
    expect(find("fla", 400)).toContain("🔥");
    expect(find("zzzzqq")).toEqual([]);
  });
  it("puts fire before a firefighter, and one tagged with it before the rest", () => {
    const all = [{ unicode: "a", label: "heart on fire", tags: ["burn", "love"] }, { unicode: "b", label: "firefighter", tags: ["fire", "firetruck"] }, { unicode: "c", label: "fire", tags: ["flame", "hot"] }];
    const own = { all, words: {} };
    expect(searchEmoji(own, "fire").map((e) => e.unicode)).toEqual(["c", "b", "a"]);
    expect(searchEmoji(own, "fla").map((e) => e.unicode)).toEqual(["c"]);
    expect(searchEmoji(own, "zzz")).toEqual([]);
  });
  it.each([
    ["lol", "😂"], ["hbd", "🎂"], ["good luck", "🍀"], ["wfh", "🏠️"], ["goat", "🐐"], ["stonks", "📈"], ["idk", "🤷"], ["i'm dead", "💀"], ["tada", "🎉"], ["+1", "👍️"], ["rupee", "₹"], ["diwali", "🪔"], ["mind blown", "🤯"], ["table flip", "(╯°□°)╯︵ ┻━┻"], ["infinity", "∞"], ["squared", "²"],
  ])("knows what %s means", (q, want) => expect(find(q)).toContain(want));
  it.each([["brithday", "🎂"], ["hapy", "😊"], ["piza", "🍕"], ["elefant", "🐘"], ["congradulations", "🎉"], ["guitr", "🎸"], ["brithd", "🎂"]])("forgives %s", (q, want) => expect(find(q, 12)).toContain(want));
  it("tells +1 and -1 apart", () => {
    expect(find("+1", 1)[0]).toBe("👍️");
    expect(searchEmoji(list, "-1")[0].label).toBe("thumbs down");
    expect(searchEmoji(list, ":-1:")[0].label).toBe("thumbs down");
  });
  it("takes words in any order and other forms, and skips filler", () => {
    expect(find("heart red", 3)).toContain("❤️");
    expect(find("the dancing woman", 3)).toContain("💃");
    expect(find("happy birthday mom", 12)).toContain("🎂");
    expect(find("happy brithday").length).toBe(8);
    expect(find("shrug", 1)).toEqual(["🤷"]);
    expect(find("hugs")).toContain("🤗");
  });
  it("finds a pasted emoji", () => {
    expect(find("🔥", 1)).toEqual(["🔥"]);
    expect(find("❤", 1)).toEqual(["❤️"]);
    // In the skin tone it was pasted in, two people too, and not in the one set.
    for (const e of ["👋🏽", "👍🏿", "🧑🏻‍🤝‍🧑🏿"]) expect(find(e, 1)).toEqual([e]);
    expect(searchEmoji(list, "👋🏽")[0].skins).toBeUndefined();
  });
  it("is quick enough to run on every key", () => {
    find("warm up");
    const from = performance.now();
    for (const q of ["b", "br", "bri", "brithday", "s", "happy birthday"]) find(q);
    expect(performance.now() - from).toBeLessThan(600);
  });
});

describe("the emoji list", () => {
  it("has every emoji, every skin tone, and each thing once", () => {
    const known = new Set(list.all.flatMap((e) => [e.unicode, ...(e.skins ?? [])]));
    for (const e of raw as { unicode: string; label: string; group?: number; skins?: { unicode: string }[] }[]) {
      if (e.group === 2 && e.label.includes("skin tone")) continue;
      for (const u of [e.unicode, ...(e.skins ?? []).map((s) => s.unicode)]) expect(known.has(u), u).toBe(true);
    }
    expect(new Set(list.all.map((e) => e.unicode)).size).toBe(list.all.length);
  });
  it("only points words at emoji it has", () => {
    const known = new Set(list.all.map((e) => e.unicode.replace(/\ufe0f/g, "")));
    for (const [said, emoji] of Object.entries(more.words)) for (const { segment } of new Intl.Segmenter().segment(emoji)) expect(known.has(segment.replace(/\ufe0f/g, "")), `${said}: ${segment}`).toBe(true);
  });
});
