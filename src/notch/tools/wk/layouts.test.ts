import { describe, expect, it } from "vitest";
import { grid, PRESETS, presetOf } from "./layouts";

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
});
