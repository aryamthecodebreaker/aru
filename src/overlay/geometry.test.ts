import { describe, expect, it } from "vitest";
import { besidePointer, findEdges, nearScreen, rectOf, screenToImage, toGlobal, toLocal, viewOrigin } from "./geometry";

function img(w: number, h: number, paint: (x: number, y: number) => number) {
  const d = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const v = paint(x, y);
      const i = (y * w + x) * 4;
      d[i] = d[i + 1] = d[i + 2] = v;
      d[i + 3] = 255;
    }
  return d;
}

describe("ruler edges", () => {
  it("finds the box around a point", () => {
    // White 20x10 with a black frame at x=2, x=17, y=1, y=8.
    const d = img(20, 10, (x, y) => (x === 2 || x === 17 || y === 1 || y === 8 ? 0 : 255));
    expect(findEdges(d, 20, 10, 10, 5, 10)).toEqual({ left: 3, right: 16, top: 2, bottom: 7 });
  });
  it("tolerates small colour noise", () => {
    const d = img(10, 1, (x) => (x === 7 ? 0 : 250 - x));
    expect(findEdges(d, 10, 1, 0, 0, 12).right).toBe(6);
    expect(findEdges(d, 10, 1, 0, 0, 2).right).toBe(2);
  });
  it("stops at the image border", () => {
    const d = img(5, 5, () => 128);
    expect(findEdges(d, 5, 5, 2, 2, 0)).toEqual({ left: 0, right: 4, top: 0, bottom: 4 });
  });
});

describe("coordinates", () => {
  const m = { x: 1920, y: 0, w: 2880, h: 1800, unit: 1.5 };
  it("round-trips global and local", () => {
    expect(toLocal(m, 2070, 300)).toEqual({ x: 100, y: 200 });
    expect(toGlobal(m, 100, 200)).toEqual({ x: 2070, y: 300 });
  });
  it("keeps the point under the pointer still when zoomed", () => {
    const o = viewOrigin(600, 3);
    expect(screenToImage(600, o, 3)).toBeCloseTo(600);
    expect(screenToImage(0, viewOrigin(0, 4), 4)).toBe(0);
  });
  it("normalises rectangles", () => {
    expect(rectOf({ x: 10, y: 5 }, { x: 2, y: 9 })).toEqual({ x: 2, y: 5, w: 8, h: 4 });
  });
});

it("keeps a label by the pointer on the screen", () => {
  expect(besidePointer({ x: 100, y: 100 }, 80, 30, 1920, 1080)).toEqual({ left: 116, top: 118 });
  expect(besidePointer({ x: 1900, y: 1070 }, 80, 30, 1920, 1080)).toEqual({ left: 1804, top: 1022 });
});

describe("nearScreen", () => {
  it("draws the ring on both screens while it straddles their edge", () => {
    const right = { x: 1920, y: 0, w: 2880, h: 1800, unit: 1.5 };
    const left = { x: 0, y: 0, w: 1920, h: 1080, unit: 1 };
    const near = (m: typeof left, x: number, y: number) => nearScreen(m, toLocal(m, x, y), 90);
    expect([near(left, 1900, 500), near(right, 1900, 500)]).toEqual([true, true]);
    expect([near(left, 1000, 500), near(right, 1000, 500)]).toEqual([true, false]);
    expect([near(left, 4000, 500), near(right, 4000, 500)]).toEqual([false, true]);
  });
});
