import { describe, expect, it } from "vitest";
import { PACE_IDLE, PACE_OPEN, PACE_PILL, pillPace, statsPace } from "./pace";
import { TICKER_KEYS } from "./ticker";

const base = { open: false, away: false, message: false, ticker: [...TICKER_KEYS] };

describe("statsPace", () => {
  it("is live while the board is open, whatever the pill shows", () => {
    expect(statsPace({ ...base, open: true })).toBe(PACE_OPEN);
    expect(statsPace({ ...base, open: true, ticker: [], message: true, away: true })).toBe(PACE_OPEN);
  });
  it("slows down for a closed pill that rolls CPU or memory", () => {
    expect(statsPace(base)).toBe(PACE_PILL);
    expect(statsPace({ ...base, ticker: ["mem"] })).toBe(PACE_PILL);
  });
  it("idles when no live reading is on show", () => {
    expect(statsPace({ ...base, ticker: ["time", "battery", "mail"] })).toBe(PACE_IDLE);
    expect(statsPace({ ...base, message: true })).toBe(PACE_IDLE);
    expect(statsPace({ ...base, away: true })).toBe(PACE_IDLE);
  });
  it("never polls slower than a minute, so battery stays current", () => {
    expect(PACE_IDLE).toBeLessThanOrEqual(60_000);
    expect(PACE_OPEN).toBeLessThan(PACE_PILL);
  });
});

describe("pillPace", () => {
  const pill = { away: false, message: false, frozen: false, counting: false };
  it("keeps the seconds of a timer you can see, even when the pill holds still", () => {
    expect(pillPace({ ...pill, counting: true })).toBe(1000);
    expect(pillPace({ ...pill, frozen: true, counting: true })).toBe(1000);
  });
  it("slows down when held still, and most when out of sight or on a message", () => {
    expect(pillPace(pill)).toBe(1000);
    expect(pillPace({ ...pill, frozen: true })).toBe(5_000);
    expect(pillPace({ ...pill, frozen: true, away: true, counting: true })).toBe(60_000);
    expect(pillPace({ ...pill, message: true, counting: true })).toBe(60_000);
  });
});
