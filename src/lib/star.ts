/** The one-time "star Aru on GitHub" line in the main window. Opening GitHub or
 *  closing the line ends it for good; nothing is sent anywhere. */
export const REPO_URL = "https://github.com/aryamthecodebreaker/aru";
/** When the main window was first opened after setup, in ms. */
export const STAR_SINCE = "star.since";
/** "1" once it has been answered either way. */
export const STAR_DONE = "star.done";
const WAIT_MS = 3 * 86_400_000;

/** "start": note the time now. "ask": show the line. "no": leave them alone. */
export function starStep(all: Record<string, string>, now: number): "start" | "ask" | "no" {
  if (all[STAR_DONE] === "1") return "no";
  const since = Number(all[STAR_SINCE]);
  // Missing, unreadable, or in the future because the clock was wrong then.
  if (!(since > 0) || since > now) return "start";
  return now - since >= WAIT_MS ? "ask" : "no";
}
