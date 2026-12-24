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

/** `more` is the order behind More, once someone has arranged it by hand.
 * Panels it doesn't name (new ones, say) follow in their usual order. */
export type DockPins = { v: 1; ids: string[]; more?: string[] };

const strings = (x: unknown): string[] | null => (Array.isArray(x) ? x.filter((i) => typeof i === "string") : null);

/** The saved lists; null for one that isn't there or isn't a list. */
function saved(raw: string | undefined): { ids: string[] | null; more: string[] | null } {
  try {
    const parsed = raw ? JSON.parse(raw) : null;
    return { ids: strings(parsed?.ids), more: strings(parsed?.more) };
  } catch {
    return { ids: null, more: null };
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
  const out = [...new Set(saved(raw).ids ?? unpinned(raw, available))].filter((id) => known.has(id));
  if (known.has("home") && !out.includes("home")) out.unshift("home");
  return out;
}

/** The ids behind More, in order: everything the row doesn't hold. */
export function moreIds(raw: string | undefined, available: string[]): string[] {
  const row = new Set(dockIds(raw, available));
  const rest = available.filter((id) => !row.has(id));
  const first = (saved(raw).more ?? []).filter((id) => rest.includes(id));
  return [...new Set([...first, ...rest])];
}

/** The stored lists after arranging the icons by hand. Ids that can't be shown
 * right now (another system's, or switched off) keep their place after the
 * nearest icon before them that's still in that list. */
export function arrange(raw: string | undefined, available: string[], row: string[], more: string[]): DockPins {
  const shown = new Set(available);
  const old = saved(raw);
  const keep = (list: string[], before: string[] | null) => {
    const out = [...list];
    (before ?? []).forEach((id, i, all) => {
      if (shown.has(id) || out.includes(id)) return;
      const after = all.slice(0, i).reverse().find((x) => out.includes(x));
      out.splice(after ? out.indexOf(after) + 1 : 0, 0, id);
    });
    return out;
  };
  return { v: 1, ids: keep(row, old.ids ?? unpinned(raw, available)), more: keep(more, old.more) };
}

/** The stored list after pinning or unpinning one panel. Ids the current
 * platform can't show are kept, so a Mac doesn't erase a Windows-only pin. */
export function togglePin(raw: string | undefined, available: string[], id: string): DockPins {
  const { more } = saved(raw);
  const ids = [...new Set(saved(raw).ids ?? unpinned(raw, available))];
  return { v: 1, ids: ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id], ...(more && { more }) };
}
