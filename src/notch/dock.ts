/** Which panels sit in the board's dock. Stored as a versioned list of
 * panel ids in the "dock.pins" setting; unset means every panel, so
 * existing installs keep the full row until they choose otherwise (new ones
 * start with STARTER, set when the tour first opens). Apps
 * and the command bar always list every panel. */

export const DOCK_KEY = "dock.pins";

/** A short starting row for people who want a calmer dock. */
export const COMPACT = ["home", "news", "agents", "calendar", "timers", "mail", "clipboard", "media"];

/** The dock a new install starts with: what most people open in their first
 * week. Thirty unnamed icons in a row is a lot to meet at once. */
export const STARTER = ["home", "news", "agents", "media", "mail", "calendar", "timers", "clipboard", "shelf", "notes", "weather", "stats", "tools"];

export type DockPins = { v: 1; ids: string[] };

/** The ids to show, in order. Tolerates anything in the setting: bad JSON,
 * duplicates or ids this platform doesn't have (kept in the setting, just
 * not drawn). Home is always reachable. */
export function dockIds(raw: string | undefined, available: string[]): string[] {
  let ids: unknown = null;
  try {
    const parsed = raw ? JSON.parse(raw) : null;
    ids = parsed && typeof parsed === "object" && "ids" in parsed ? (parsed as DockPins).ids : null;
  } catch {
    ids = null;
  }
  if (!Array.isArray(ids)) return available;
  const known = new Set(available);
  const out: string[] = [];
  for (const id of ids) if (typeof id === "string" && known.has(id) && !out.includes(id)) out.push(id);
  if (known.has("home") && !out.includes("home")) out.unshift("home");
  return out;
}

/** The stored list after pinning or unpinning one panel. Ids the current
 * platform can't show are kept, so a Mac doesn't erase a Windows-only pin. */
export function togglePin(raw: string | undefined, available: string[], id: string): DockPins {
  let stored: string[] = available;
  try {
    const parsed = raw ? JSON.parse(raw) : null;
    if (parsed && Array.isArray(parsed.ids)) stored = parsed.ids.filter((x: unknown) => typeof x === "string");
  } catch {
    /* fall back to every panel */
  }
  const ids = [...new Set(stored)];
  return { v: 1, ids: ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id] };
}
