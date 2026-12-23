/** Which panels sit in the row along the bottom of the board. Stored as a
 * versioned list of panel ids in the "dock.pins" setting. Unset means nobody
 * has chosen yet: they get STARTER. The rest wait behind More, one click away,
 * and Apps and the command bar always list every panel.
 *
 * A new panel does not go in STARTER by default: it starts behind More. */

export const DOCK_KEY = "dock.pins";

/** The usual row: what most people open day to day. Thirty unnamed icons in a
 * row is a lot to search through. */
export const STARTER = ["home", "news", "agents", "media", "mail", "calendar", "timers", "clipboard", "shelf", "notes", "weather", "stats", "tools"];

export type DockPins = { v: 1; ids: string[] };

/** The saved list, or null when it isn't one. */
function saved(raw: string | undefined): string[] | null {
  try {
    const parsed = raw ? JSON.parse(raw) : null;
    return Array.isArray(parsed?.ids) ? parsed.ids.filter((x: unknown) => typeof x === "string") : null;
  } catch {
    return null;
  }
}

/** What the row holds before anyone pins anything. An empty value is what
 * "Show every panel" saved up to 0.3.24, so it still means all of them. */
const unpinned = (raw: string | undefined, available: string[]) => (raw === "" ? available : STARTER);

/** The ids to show, in order. Tolerates anything in the setting: bad JSON,
 * duplicates or ids this platform doesn't have (kept in the setting, just
 * not drawn). Home is always reachable. */
export function dockIds(raw: string | undefined, available: string[]): string[] {
  const known = new Set(available);
  const out = [...new Set(saved(raw) ?? unpinned(raw, available))].filter((id) => known.has(id));
  if (known.has("home") && !out.includes("home")) out.unshift("home");
  return out;
}

/** The stored list after pinning or unpinning one panel. Ids the current
 * platform can't show are kept, so a Mac doesn't erase a Windows-only pin. */
export function togglePin(raw: string | undefined, available: string[], id: string): DockPins {
  const ids = [...new Set(saved(raw) ?? unpinned(raw, available))];
  return { v: 1, ids: ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id] };
}
