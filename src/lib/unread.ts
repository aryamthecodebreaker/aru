import type { Unread } from "./api";

/** Unread messages across accounts. An account whose last sync failed keeps
 *  its previous, stale count, so it adds nothing to the total. */
export function unreadTotal(unread: Unread[]): number {
  return unread.reduce((n, u) => n + (u.error ? 0 : u.primary), 0);
}
