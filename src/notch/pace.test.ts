import { describe, expect, it } from "vitest";
import { PACE_IDLE, PACE_OPEN, PACE_PILL, statsPace } from "./pace";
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
