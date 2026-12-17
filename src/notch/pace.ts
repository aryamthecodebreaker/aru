// How often the notch asks for machine stats (CPU, memory, network,
// battery). Aru runs all day, so a closed pill that shows no live reading
// shouldn't wake the machine every two seconds. Pure, so it can be tested.
import type { TickerKey } from "./ticker";

/** Board open: the Stats panel graphs and the header battery stay live. */
export const PACE_OPEN = 2000;
/** Closed pill rolling CPU or memory: a reading every few seconds is plenty for a glance. */
export const PACE_PILL = 5000;
/** Nothing live on show (only battery, or the pill is hidden). */
export const PACE_IDLE = 60_000;

export type PaceInput = {
  /** The board, command bar or a pinned board is showing. */
  open: boolean;
  /** The pill is tucked away behind a full-screen app. */
  away: boolean;
  /** A custom pill message replaces the ticker. */
  message: boolean;
  /** Ticker readings the user has turned on. */
  ticker: readonly TickerKey[];
};

export function statsPace(p: PaceInput): number {
  if (p.open) return PACE_OPEN;
  if (p.away || p.message) return PACE_IDLE;
  return p.ticker.includes("cpu") || p.ticker.includes("mem") ? PACE_PILL : PACE_IDLE;
}
