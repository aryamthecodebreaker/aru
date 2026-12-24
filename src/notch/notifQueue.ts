// Alerts waiting their turn on the notch: other apps' notifications and
// device batteries. Pure, so it can be tested.
import type { Alert } from "../lib/api";

export type Waiting = Alert & { /** How many it stands for, when an app sent several. */ count?: number };

/** More apps than this waiting: one line sums them up instead of a parade. */
const IN_TURN = 2;

/** One line per app: its newest message, and how many there are. */
export function hold(queue: Waiting[], a: Waiting): Waiting[] {
  const at = a.kind === "notif" ? queue.findIndex((q) => q.kind === "notif" && q.from === a.from) : -1;
  if (at < 0) return [...queue, a];
  return queue.map((q, i) => (i === at ? { ...a, count: (q.count ?? 1) + (a.count ?? 1) } : q));
}

/** What to show next, and what is left after it. Notifications stay in line
 *  while `fullscreen`; a low battery is still worth saying. */
export function next(queue: Waiting[], fullscreen = false): [Waiting | null, Waiting[]] {
  const notifs = queue.filter((q) => q.kind === "notif");
  const others = queue.filter((q) => q.kind !== "notif");
  if (others.length) return [others[0], queue.filter((q) => q !== others[0])];
  if (fullscreen) return [null, queue];
  if (notifs.length <= IN_TURN) return [notifs[0] ?? null, notifs.slice(1)];
  const total = notifs.reduce((n, q) => n + (q.count ?? 1), 0);
  return [{ kind: "notif", title: `${total} new notifications`, body: notifs.map((q) => q.from).join(", "), art: null }, []];
}
