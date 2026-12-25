import { describe, expect, it } from "vitest";
import { inBatches, lanes } from "./batches";

const tick = () => new Promise((r) => setTimeout(r));

describe("inBatches", () => {
  it("does everything in order, never more than `side` at once", async () => {
    const seen: number[][] = [];
    let now = 0;
    let most = 0;
    await inBatches([1, 2, 3, 4, 5, 6, 7], 2, 2, () => true, async (b) => {
      seen.push(b);
      most = Math.max(most, ++now);
      await tick();
      now--;
    });
    expect(seen).toEqual([[1, 2], [3, 4], [5, 6], [7]]);
    expect(most).toBe(2);
  });

  it("starts nothing more once the folder has changed", async () => {
    let live = true;
    let started = 0;
    await inBatches(Array.from({ length: 60 }, (_, i) => i), 2, 2, () => live, async () => {
      if (++started === 4) live = false;
      await tick();
    });
    expect(started).toBe(4);
  });

  it("carries on after a batch that fails", async () => {
    const done: number[] = [];
    await inBatches([1, 2, 3], 1, 1, () => true, async ([n]) => {
      if (n === 1) throw new Error("no");
      done.push(n);
    });
    expect(done).toEqual([2, 3]);
  });
});

it("lanes: half the cores, between one and the most", () => {
  expect([1, 2, 4, 6, 16].map((c) => lanes(4, c))).toEqual([1, 1, 2, 3, 4]);
});
