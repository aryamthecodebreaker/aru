/** "What's on" and "which call can I join" are different questions. A focus
 *  block can be on now while a call starts in four minutes: Home shows the
 *  block, and both Home and the command bar offer "Join <call>". One
 *  selector answers both, so the two places never disagree. */
import type { CalEvent } from "./api";
import { meetingUrl } from "./links";
import { MY_EVENTS } from "./api";

/** A call counts as joinable from this long before it starts. */
export const JOIN_LEAD_MS = 15 * 60_000;

export type Call = {
  /** Which occurrence: a repeating meeting has one id per day. */
  key: string;
  title: string;
  /** Account (or "My events") the call came from, for a chooser. */
  source: string;
  start: number; // ms
  end: number; // ms
  url: string;
};

export const callKey = (e: CalEvent) => `${e.account}\u0000${e.id}\u0000${e.start}`;

/** The event on now, else the next timed one, for context. An all-day entry
 *  (a public holiday from a subscribed calendar, say) only shows on its own
 *  day: a holiday a week away isn't "Up next". */
export function nowOrNext(events: CalEvent[], now: number): CalEvent | undefined {
  const live = events.filter((e) => e.end * 1000 > now).sort((a, b) => a.start - b.start);
  return live.find((e) => !e.all_day) ?? live.find((e) => e.start * 1000 <= now);
}

/** Calls you can join now: on now or starting within 15 minutes, with a
 *  video link, soonest first. All-day and finished events never count. */
export function joinableCalls(events: CalEvent[], now: number): Call[] {
  const out: Call[] = [];
  const seen = new Set<string>();
  for (const e of [...events].sort((a, b) => a.start - b.start || a.title.localeCompare(b.title))) {
    if (e.all_day || e.end * 1000 <= now || e.start * 1000 - now > JOIN_LEAD_MS) continue;
    const url = meetingUrl(e);
    if (!url) continue;
    // The same meeting on two calendars (you and a shared one) is one call.
    const dup = `${url}\u0000${e.start}`;
    if (seen.has(dup)) continue;
    seen.add(dup);
    out.push({ key: callKey(e), title: e.title || "(no title)", source: e.account === MY_EVENTS ? "My events" : e.account, start: e.start * 1000, end: e.end * 1000, url });
  }
  return out;
}

/** Check a call against fresh events right before opening it: it may have
 *  been moved, cancelled, or given a new link since it was shown. Returns
 *  the up-to-date call, or why it's gone. */
export function revalidate(call: Call, fresh: CalEvent[], now: number): { call: Call } | { gone: string } {
  const match = joinableCalls(fresh, now).find((c) => c.key === call.key);
  if (match) return { call: match };
  const same = fresh.find((e) => callKey(e) === call.key);
  if (same && same.end * 1000 <= now) return { gone: `${call.title} has ended.` };
  if (same) return { gone: `${call.title} no longer has a call link.` };
  return { gone: `${call.title} was moved or cancelled.` };
}
