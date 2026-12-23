/** How the notch behaves and looks, switched on Home and in Settings. */

/** "1": hovering the pill makes it wiggle and glow; a click opens the board.
 *  Rust reads the same key (`notch::click_to_open`). */
export const CLICK_OPEN_KEY = "notch.click_open";

/** "1": the pill stays in sight over a full-screen app instead of tucking
 *  away. Windows only: on a Mac it always stays, and Linux desktops put the
 *  full-screen app on top. Rust reads the same key
 *  (`notch::stays_over_fullscreen`). */
export const OVER_FULLSCREEN_KEY = "notch.over_fullscreen";

/** "1": a wave of colour flows around the notch. */
export const WAVE_KEY = "notch.wave";
