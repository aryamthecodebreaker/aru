import { describe, expect, it } from "vitest";
import { grid, gridOf, miniMap, PRESETS, presetOf } from "./layouts";

describe("window layouts", () => {
  it("every preset tiles the screen exactly", () => {
    for (const p of PRESETS) {
      const area = p.zones.reduce((a, z) => a + z.w * z.h, 0);
      expect(area, p.id).toBeCloseTo(1, 6);
      for (const z of p.zones) {
        expect(z.x).toBeGreaterThanOrEqual(0);
        expect(z.y).toBeGreaterThanOrEqual(0);
        expect(z.x + z.w).toBeLessThanOrEqual(1.000001);
        expect(z.y + z.h).toBeLessThanOrEqual(1.000001);
      }
      expect(p.zones.length).toBeLessThanOrEqual(9);
    }
  });
  it("finds the preset a saved layout came from", () => {
    expect(presetOf(grid(2, 2))?.id).toBe("grid-4");
    expect(presetOf(grid(4, 1))).toBeUndefined();
  });
  it("tells an even grid from a layout of your own", () => {
    expect(gridOf(grid(4, 3))).toEqual([4, 3]);
    expect(gridOf(PRESETS.find((p) => p.id === "grid-4")!.zones)).toEqual([2, 2]);
    expect(gridOf([{ x: 0, y: 0, w: 0.7, h: 1 }, { x: 0.7, y: 0, w: 0.3, h: 1 }])).toBeNull();
  });
  it("shrinks windows on two screens into one small picture", () => {
    expect(miniMap([{ x: -1000, y: 0, w: 1000, h: 500 }, { x: 0, y: 0, w: 1000, h: 1000 }])).toEqual([
      { x: 0, y: 0, w: 0.5, h: 0.5 },
      { x: 0.5, y: 0, w: 0.5, h: 1 },
    ]);
    expect(miniMap([])).toEqual([]);
  });
});
