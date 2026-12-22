// How a detected subscription is described: a renewal Aru guessed must never
// read like one a receipt confirmed.
import type { Subscription } from "./api";
import { dayMonth, money, relative } from "./format";

export function subLine(x: Subscription, now: number): string {
  const every = x.period === "year" ? "Yearly" : "Monthly";
  const when = relative(x.next_renewal * 1000, now);
  switch (x.basis) {
    case "stated":
      return `${every}, shown on receipt · renews ${when}`;
    case "repeated":
      return `${every} by the dates · estimated next charge ${when}`;
    default:
      return `Possible repeat purchase · ${x.charges} charges`;
  }
}

/** The evidence: when it was charged. */
export function subEvidence(x: Subscription): string {
  return `Charged ${x.dates.map((d) => dayMonth(d * 1000)).join(", ")}`;
}

export const subKey = (x: Subscription) => `${x.name}/${x.currency}/${x.dates[0] ?? 0}`;

/** Rough monthly cost, one total per currency: yearly plans divided by 12,
 *  rounded to whole units since it's only "about". A possible repeat (one month-apart pair) isn't counted as a plan. */
export function monthlyTotals(list: Subscription[]): { currency: string; amount_minor: number }[] {
  const by = new Map<string, number>();
  for (const x of list) {
    if (x.basis === "possible") continue;
    by.set(x.currency, (by.get(x.currency) ?? 0) + (x.period === "year" ? x.amount_minor / 12 : x.amount_minor));
  }
  return [...by].map(([currency, amount]) => ({ currency, amount_minor: Math.round(amount / 100) * 100 }));
}

/** "about ₹1,899 + $20 a month", or "" when nothing repeats. */
export function monthlyLine(list: Subscription[]): string {
  const totals = monthlyTotals(list);
  return totals.length ? `about ${totals.map((t) => money(t.amount_minor, t.currency)).join(" + ")} a month` : "";
}
