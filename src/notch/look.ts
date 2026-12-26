/** How the notch behaves and looks, switched on Home and in Settings. */

/** "1": hovering the pill makes it wiggle and glow; a click opens the board.
 *  Rust reads the same key (`notch::click_to_open`). */
export const CLICK_OPEN_KEY = "notch.click_open";

/** "1": the pill stays in sight over a full-screen app instead of tucking
 *  away. Windows and Linux: on a Mac it always stays. Rust reads the same key
 *  (`notch::stays_over_fullscreen`) and says where it works
 *  (`notch::can_stay_over`). */
export const OVER_FULLSCREEN_KEY = "notch.over_fullscreen";

/** "1": a wave of colour flows around the notch. */
export const WAVE_KEY = "notch.wave";

/** How big the notch is: "1" is 100%. Rust reads and limits it the same way
 *  (`notch::zoom_from`). */
export const SCALE_KEY = "notch.scale";
export const SCALE_MIN = 80;
export const SCALE_MAX = 130;
export const SCALE_STEP = 5;

/** The saved size in percent. */
export function scaleOf(saved: string | undefined): number {
  const pct = Math.round(Number(saved || 1) * 100);
  return Number.isFinite(pct) ? Math.min(SCALE_MAX, Math.max(SCALE_MIN, pct)) : 100;
}

/** One step bigger (1) or smaller (-1), landing on a multiple of the step. */
export function stepScale(pct: number, dir: 1 | -1): number {
  const next = dir > 0 ? Math.floor(pct / SCALE_STEP) + 1 : Math.ceil(pct / SCALE_STEP) - 1;
  return Math.min(SCALE_MAX, Math.max(SCALE_MIN, next * SCALE_STEP));
}
