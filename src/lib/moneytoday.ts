// Today's money for the Home tile, from the full-day summary (never from a
// capped list of recent rows, which silently drops earlier receipts).
import type { Totals } from "./api";

export type TodayMoney = { currency: string; income: number; spent: number; /** Other currencies seen today. */ others: number };

/** Local midnight and the next local midnight, in epoch seconds. */
export function dayBounds(nowMs: number): [number, number] {
  const start = new Date(nowMs);
  start.setHours(0, 0, 0, 0);
  const end = new Date(start);
  end.setDate(end.getDate() + 1); // DST-safe: not +86 400 s
  return [start.getTime() / 1000, end.getTime() / 1000];
}

/** The preferred currency's totals, else the first currency that had activity. */
export function todayMoney(totals: Totals[], preferred: string): TodayMoney {
  const active = totals.filter((t) => t.income_minor || t.spent_minor);
  const pick = active.find((t) => t.currency === preferred) ?? active[0];
  if (!pick) return { currency: preferred, income: 0, spent: 0, others: 0 };
  return { currency: pick.currency, income: pick.income_minor, spent: pick.spent_minor, others: active.length - 1 };
}
