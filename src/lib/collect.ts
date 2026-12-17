/** On / paused / off state for things Aru collects in the background
 * (clipboard history, screen time). Mirrors clipboard::collecting in Rust:
 * the background loop reads the same two settings. */
export type CollectState = { kind: "on" } | { kind: "off" } | { kind: "paused"; until: number };

export const PAUSE_MS = 15 * 60_000;

export function collectState(mode: string | undefined, pauseUntil: string | undefined, now: number): CollectState {
  if (mode === "off" || mode === "0") return { kind: "off" };
  const until = Number(pauseUntil);
  if (pauseUntil && Number.isFinite(until) && now < until) return { kind: "paused", until };
  return { kind: "on" };
}
