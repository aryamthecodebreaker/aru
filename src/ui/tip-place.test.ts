import { describe, expect, it } from "vitest";
import { placeTip } from "./tip-place";

const inside = { left: 100, top: 0, right: 900, bottom: 480 };
const tip = { width: 120, height: 20 };

describe("placeTip", () => {
  it("sits under a button, centred on the pointer", () => {
    expect(placeTip({ left: 300, top: 40, right: 340, bottom: 70 }, { x: 320, y: 50 }, tip, inside)).toEqual({ left: 260, top: 76 });
  });
  it("goes above when there is no room below", () => {
    expect(placeTip({ left: 300, top: 440, right: 340, bottom: 470 }, { x: 320, y: 450 }, tip, inside).top).toBe(414);
  });
  it("stays inside the board at both ends", () => {
    const at = (x: number) => placeTip({ left: x - 5, top: 40, right: x + 5, bottom: 70 }, { x, y: 50 }, tip, inside).left;
    expect(at(105)).toBe(106);
    expect(at(895)).toBe(774);
  });
  it("follows the pointer over something tall", () => {
    expect(placeTip({ left: 100, top: 50, right: 800, bottom: 300 }, { x: 400, y: 120 }, tip, inside).top).toBe(138);
  });
  it("goes to the right of a list item, level with it", () => {
    expect(placeTip({ left: 100, top: 100, right: 200, bottom: 130 }, { x: 150, y: 110 }, tip, inside, true)).toEqual({ left: 206, top: 105 });
  });
});
