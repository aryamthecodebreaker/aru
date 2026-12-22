/** Headings for lists sorted by date: mail and transactions. */
import { dayShort, monthYear, startOfDay } from "./format";

const daysAgo = (ms: number, now: number) => Math.round((startOfDay(now) - startOfDay(ms)) / 86_400_000);

/** "Today", "Yesterday", then "Mon, 7 Dec". */
export function dayHeading(ms: number, now: number): string {
  const ago = daysAgo(ms, now);
  if (ago === 0) return "Today";
  if (ago === 1) return "Yesterday";
  return dayShort(ms);
}

/** Coarser, for a long list: "Today", "Yesterday", "Last 7 days", then the month. */
export function mailHeading(ms: number, now: number): string {
  const ago = daysAgo(ms, now);
  if (ago <= 0) return "Today";
  if (ago === 1) return "Yesterday";
  if (ago < 7) return "Last 7 days";
  return monthYear(ms);
}

/** Runs of neighbours with the same heading, in the order given. */
export function runs<T>(items: T[], heading: (item: T) => string): { heading: string; items: T[] }[] {
  const out: { heading: string; items: T[] }[] = [];
  for (const item of items) {
    const h = heading(item);
    const last = out[out.length - 1];
    if (last?.heading === h) last.items.push(item);
    else out.push({ heading: h, items: [item] });
  }
  return out;
}
