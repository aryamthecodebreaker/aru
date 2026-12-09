import { describe, expect, it } from "vitest";
import { columns, glyph, HAS_GLYPH } from "./ledfont";

describe("led font", () => {
  it("every glyph is 7 rows of equal width", () => {
    const chars = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;!?'\"-+=/\\()[]_%#&*@$<>|°₹↑↓→·♪▲▼";
    for (const ch of chars) {
      const g = glyph(ch);
      expect(g.rows.length, ch).toBe(7);
      for (const r of g.rows) expect(r.length, ch).toBe(g.w);
    }
  });
  it("lowercase maps to capitals", () => {
    expect(glyph("a")).toEqual(glyph("A"));
    expect(HAS_GLYPH("z")).toBe(true);
  });
  it("lays out with one-dot gaps", () => {
    // "I" (3) + gap (1) + "1" (5)
    expect(columns("I1").length).toBe(9);
    expect(columns("").length).toBe(0);
    expect(columns(":").every((c) => c.length === 7)).toBe(true);
  });
});
