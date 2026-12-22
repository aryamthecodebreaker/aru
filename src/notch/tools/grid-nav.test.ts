import { describe, expect, it } from "vitest";
import { nextTile } from "./grid-nav";

// Two groups: four tiles then one, then a group of two.
const tiles = [
  { x: 0, y: 0 }, { x: 100, y: 0 }, { x: 200, y: 0 }, { x: 300, y: 0 },
  { x: 0, y: 80 },
  { x: 0, y: 200 }, { x: 100, y: 200 },
];

describe("arrow keys in the tools grid", () => {
  it("steps left and right through every tile", () => {
    expect(nextTile(tiles, 0, "ArrowRight")).toBe(1);
    expect(nextTile(tiles, 4, "ArrowRight")).toBe(5);
    expect(nextTile(tiles, 0, "ArrowLeft")).toBeNull();
    expect(nextTile(tiles, 6, "ArrowRight")).toBeNull();
  });
  it("goes to the nearest tile in the next row, across groups", () => {
    expect(nextTile(tiles, 2, "ArrowDown")).toBe(4);
    expect(nextTile(tiles, 4, "ArrowDown")).toBe(5);
    expect(nextTile(tiles, 6, "ArrowUp")).toBe(4);
    expect(nextTile(tiles, 6, "ArrowDown")).toBeNull();
  });
  it("leaves the top row for the search box, and ignores other keys", () => {
    expect(nextTile(tiles, 3, "ArrowUp")).toBe(-1);
    expect(nextTile(tiles, 3, "Enter")).toBeNull();
  });
});
