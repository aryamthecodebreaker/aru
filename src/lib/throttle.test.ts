import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { throttle } from "./throttle";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

it("runs at once, then at the set pace, and ends on the last value", () => {
  const seen: number[] = [];
  const send = throttle(150, (v: number) => seen.push(v));
  send(1);
  expect(seen).toEqual([1]);
  for (let i = 2; i <= 7; i++) {
    send(i);
    vi.advanceTimersByTime(50);
  }
  // 300 ms of dragging: two more on the way, not one per move.
  expect(seen).toEqual([1, 4, 7]);
  send(8);
  vi.advanceTimersByTime(500);
  expect(seen).toEqual([1, 4, 7, 8]);
  // After a rest, the next one is immediate again.
  send(9);
  expect(seen[seen.length - 1]).toBe(9);
});
