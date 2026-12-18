import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { chimeOf, isRinging, onRinging, ring, ringSeconds, RING_EVERY_S, RING_MAX_S, repeatLevel, stopRing, volumeOf } from "./chime";

describe("timer sound settings", () => {
  it("defaults to the bell, keeps Off, and ignores junk", () => {
    expect(chimeOf(undefined)).toBe("bell");
    expect(chimeOf("off")).toBe("off");
    expect(chimeOf("marimba")).toBe("marimba");
    expect(chimeOf("<script>")).toBe("bell");
  });
  it("reads volume in range", () => {
    expect(volumeOf(undefined)).toBe(0.8);
    expect(volumeOf("")).toBe(0.8);
    expect(volumeOf("0.3")).toBe(0.3);
    expect(volumeOf("7")).toBe(1);
    expect(volumeOf("nope")).toBe(0.8);
  });
  it("rings a countdown up to 30 s, a Pomodoro phase briefly, once with repeat off", () => {
    expect(ringSeconds("timer", true)).toBe(RING_MAX_S);
    expect(ringSeconds("focus", true)).toBeLessThan(10);
    expect(ringSeconds("timer", false)).toBe(RING_EVERY_S);
  });
  it("starts gentle and builds to full volume", () => {
    expect(repeatLevel(0)).toBeLessThan(1);
    expect(repeatLevel(1)).toBeGreaterThan(repeatLevel(0));
    expect(repeatLevel(5)).toBe(1);
  });
});

describe("ringing", () => {
  let played = 0;
  beforeEach(() => {
    vi.useFakeTimers();
    played = 0;
    // Just enough Web Audio to count phrases.
    const node = () => ({ connect: (n: unknown) => n ?? node(), disconnect() {}, gain: param(), frequency: param(), type: "", start() {}, stop() {} });
    const param = () => ({ value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {} });
    class FakeCtx {
      state = "running";
      currentTime = 0;
      destination = node();
      createGain() {
        played++;
        return node();
      }
      createOscillator() {
        return node();
      }
      resume() {
        return Promise.resolve();
      }
    }
    vi.stubGlobal("AudioContext", FakeCtx);
    vi.stubGlobal("window", globalThis);
  });
  afterEach(() => {
    stopRing();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("repeats until the time is up, then stops by itself", () => {
    const seen: boolean[] = [];
    const off = onRinging((on) => seen.push(on));
    ring("beeps", 1, RING_MAX_S);
    expect(isRinging()).toBe(true);
    // Each "beeps" phrase makes 1 output gain + 4 beep gains.
    const perPhrase = played;
    vi.advanceTimersByTime(RING_MAX_S * 1000 + 5000);
    expect(played / perPhrase).toBe(RING_MAX_S / RING_EVERY_S);
    expect(isRinging()).toBe(false);
    expect(seen).toEqual([true, false]);
    off();
  });

  it("stops at once when you look", () => {
    ring("bell", 1, RING_MAX_S);
    const before = played;
    stopRing();
    vi.advanceTimersByTime(10_000);
    expect(played).toBe(before);
    expect(isRinging()).toBe(false);
  });

  it("with the sound off, plays nothing but still flashes", () => {
    ring("off", 1, 5);
    expect(played).toBe(0);
    expect(isRinging()).toBe(true);
    vi.advanceTimersByTime(5000);
    expect(isRinging()).toBe(false);
  });
});
