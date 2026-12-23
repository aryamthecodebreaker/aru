import { describe, expect, it } from "vitest";
import { lineAt, livePosition, parseLrc } from "./lyrics";

describe("parseLrc", () => {
  it("reads times, repeats, breaks and word times, in order", () => {
    const lrc = "[ar:Lumen Tide]\r\n[00:12.50] first\r\n[01:02.5][00:20.00]again and again\n[00:15.00]\n[00:30]<00:30.10>word <00:30.60>by word\nno time here";
    expect(parseLrc(lrc)).toEqual([
      { at: 12.5, text: "first" },
      { at: 15, text: "" },
      { at: 20, text: "again and again" },
      { at: 30, text: "word by word" },
      { at: 62.5, text: "again and again" },
    ]);
  });
  it("applies the file's offset and never goes below zero", () => {
    expect(parseLrc("[offset:+500]\n[00:00.20]a\n[00:10.00]b").map((l) => l.at)).toEqual([0, 9.5]);
  });
  it("has no lines for plain text", () => expect(parseLrc("just words\n[Chorus] more")).toEqual([]));
});

describe("lineAt", () => {
  const lines = [5, 10, 10, 20].map((at) => ({ at, text: "" }));
  it("finds the line being sung", () => {
    expect([0, 5, 9.9, 10, 19, 500].map((p) => lineAt(lines, p))).toEqual([-1, 0, 0, 2, 2, 3]);
    expect(lineAt([], 3)).toBe(-1);
  });
});

describe("livePosition", () => {
  const m = { playing: true, position_s: 60, duration_s: 200, at_ms: 1_000_000 };
  it("counts on from the last report", () => {
    expect(livePosition(m, 1_010_000)).toBe(70);
    expect(livePosition({ ...m, rate: 1.5 }, 1_010_000)).toBe(75);
    expect(livePosition({ ...m, playing: false }, 1_010_000)).toBe(60);
    expect(livePosition(m, 9_000_000)).toBe(200);
    expect(livePosition(m, 900_000)).toBe(60);
    expect(livePosition({ ...m, position_s: null }, 1_010_000)).toBeNull();
  });
});
