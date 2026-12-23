// Notifications waiting their turn on the notch. Pure, so it can be tested.
import type { Alert } from "../lib/api";

export type Waiting = Alert & { /** How many it stands for, when an app sent several. */ count?: number };

/** More apps than this waiting: one line sums them up instead of a parade. */
const IN_TURN = 2;

/** One line per app: its newest message, and how many there are. */
export function hold(queue: Waiting[], a: Waiting): Waiting[] {
  const at = queue.findIndex((q) => q.from === a.from);
  if (at < 0) return [...queue, a];
  return queue.map((q, i) => (i === at ? { ...a, count: (q.count ?? 1) + (a.count ?? 1) } : q));
}

/** What to show next, and what is left after it. */
export function next(queue: Waiting[]): [Waiting | null, Waiting[]] {
  if (queue.length <= IN_TURN) return [queue[0] ?? null, queue.slice(1)];
  const total = queue.reduce((n, q) => n + (q.count ?? 1), 0);
  return [{ kind: "notif", title: `${total} new notifications`, body: queue.map((q) => q.from).join(", "), art: null }, []];
}
