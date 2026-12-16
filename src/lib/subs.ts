// How a detected subscription is described: a renewal Aru guessed must never
// read like one a receipt confirmed.
import type { Subscription } from "./api";
import { dayMonth, relative } from "./format";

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
