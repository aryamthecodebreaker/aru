import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { keepFresh, retryWait } from "./retry";

const EVERY = 30 * 60_000;
beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

it("waits 2, 5, 10, 20... seconds, up to the normal wait", () => {
  expect([0, 1, 2, 3, 4, 9, 10, 11, 5000].map((n) => retryWait(n, EVERY) / 1000)).toEqual([1800, 2, 5, 10, 20, 640, 1280, 1800, 1800]);
});

it("a start before the network is up is made up for in seconds, then back to normal", async () => {
  let up = false;
  const job = vi.fn(() => (up ? Promise.resolve() : Promise.reject("offline")));
  const k = keepFresh(job, EVERY);
  k.run();
  await vi.advanceTimersByTimeAsync(5000);
  up = true;
  await vi.advanceTimersByTimeAsync(5000);
  expect(job).toHaveBeenCalledTimes(3); // at 0, 2 and 7 s
  await vi.advanceTimersByTimeAsync(EVERY - 5000);
  expect(job).toHaveBeenCalledTimes(3);
  await vi.advanceTimersByTimeAsync(5000);
  expect(job).toHaveBeenCalledTimes(4);
  k.stop();
});

it("offline for a day settles at one try per normal wait", async () => {
  const job = vi.fn(() => Promise.reject("offline"));
  const k = keepFresh(job, EVERY);
  k.run();
  await vi.advanceTimersByTimeAsync(12 * 3600_000);
  const half = job.mock.calls.length;
  await vi.advanceTimersByTimeAsync(12 * 3600_000);
  expect(job.mock.calls.length - half).toBe(24);
  expect(half).toBeLessThanOrEqual(24 + 11);
  k.stop();
  await vi.advanceTimersByTimeAsync(EVERY * 2);
  expect(job.mock.calls.length - half).toBe(24);
});

it("coming back online asks once, only after a failure, never twice at a time", async () => {
  let answer: (ok: boolean) => void = () => {};
  const job = vi.fn(() => new Promise<void>((yes, no) => (answer = (ok) => (ok ? yes() : no("offline")))));
  const k = keepFresh(job, EVERY);
  k.run();
  k.online();
  k.run();
  expect(job).toHaveBeenCalledTimes(1); // still waiting for the first
  answer(false);
  await vi.advanceTimersByTimeAsync(100);
  k.online();
  k.online();
  expect(job).toHaveBeenCalledTimes(2);
  answer(true);
  await vi.advanceTimersByTimeAsync(100);
  k.online();
  expect(job).toHaveBeenCalledTimes(2); // nothing is missing
  k.stop();
});

it("a line that comes and goes costs at most 20 extra tries an hour", async () => {
  const at: number[] = [];
  const k = keepFresh(() => (at.push(Date.now()), Promise.reject("offline")), EVERY);
  k.run();
  for (let s = 0; s < 4 * 3600; s += 30) {
    await vi.advanceTimersByTimeAsync(30_000);
    k.online();
  }
  const busiest = Math.max(...at.map((t) => at.filter((x) => x >= t && x < t + 3600_000).length));
  expect(busiest).toBeLessThanOrEqual(22);
  expect(busiest).toBeGreaterThan(15);
  k.stop();
});

it("a forced run replaces the one in flight", async () => {
  const answers: ((ok: boolean) => void)[] = [];
  const job = vi.fn((_force: boolean) => new Promise<void>((yes, no) => answers.push((ok) => (ok ? yes() : no("offline")))));
  const k = keepFresh(job, EVERY);
  k.run();
  k.run(true);
  expect(job.mock.calls).toEqual([[false], [true]]);
  answers[1](true);
  answers[0](false);
  await vi.advanceTimersByTimeAsync(EVERY - 1000);
  expect(job).toHaveBeenCalledTimes(2); // the old one's failure doesn't count
  k.stop();
});
