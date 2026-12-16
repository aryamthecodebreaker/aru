// Which command-bar row Enter will run. A row the user picked (arrow keys or
// pointer) is remembered by its id, not its position: results can re-rank
// while the bar is open (an agent starts waiting, a call becomes joinable),
// and Enter must never land on whatever slid into the old position.

export type Pick = {
  /** Id of the row the user deliberately chose, if any. */
  id: string | null;
  /** The chosen row went away: wait for a new choice before Enter runs anything. */
  lost: boolean;
};

export const NO_PICK: Pick = { id: null, lost: false };

/** Index of the highlighted row, or -1 for none. With no choice made, the top row. */
export function selectedIndex(ids: string[], p: Pick): number {
  if (p.id != null) return ids.indexOf(p.id);
  if (p.lost || !ids.length) return -1;
  return 0;
}

/** After the results change: forget a choice whose row is gone. */
export function reconcile(ids: string[], p: Pick): Pick {
  return p.id != null && !ids.includes(p.id) ? { id: null, lost: true } : p;
}

/** Arrow keys: move from the highlighted row (or from the top/bottom when there is none). */
export function step(ids: string[], p: Pick, by: 1 | -1): Pick {
  if (!ids.length) return p;
  const cur = selectedIndex(ids, p);
  const next = cur < 0 ? (by > 0 ? 0 : ids.length - 1) : Math.max(0, Math.min(ids.length - 1, cur + by));
  return { id: ids[next], lost: false };
}
