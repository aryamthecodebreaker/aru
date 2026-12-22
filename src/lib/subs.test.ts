import { describe, expect, it } from "vitest";
import type { Subscription } from "./api";
import { monthlyLine, monthlyTotals, subLine } from "./subs";

const now = Date.UTC(2026, 0, 1, 12);
const fixture: Subscription = {
  name: "Example Reading Plan",
  amount_minor: 1234,
  currency: "USD",
  period: "month",
  last_charged: now / 1000 - 30 * 86_400,
  next_renewal: now / 1000 + 90 * 60,
  charges: 2,
  ai: false,
  basis: "stated",
  dates: [],
};

describe("subLine", () => {
  it("shows a confirmed monthly renewal as stated on a receipt", () => {
    expect(subLine(fixture, now)).toBe("Monthly, shown on receipt · renews in 1h 30m");
  });

  it("labels a yearly interval from charge dates as an estimate, not a confirmed renewal", () => {
    const subscription = { ...fixture, period: "year", basis: "repeated" as const };
    expect(subLine(subscription, now)).toBe("Yearly by the dates · estimated next charge in 1h 30m");
  });

  it("reports possible repeats without asserting a period or forecasting a charge", () => {
    expect(subLine({ ...fixture, basis: "possible" }, now)).toBe("Possible repeat purchase · 2 charges");
  });
});

describe("monthlyTotals", () => {
  const plan = (amount_minor: number, currency: string, more: Partial<Subscription> = {}): Subscription => ({ ...fixture, amount_minor, currency, ...more });

  it("adds each currency on its own, with yearly plans spread over 12 months", () => {
    const list = [plan(2000, "USD"), plan(189900, "INR"), plan(120000, "INR", { period: "year" })];
    expect(monthlyTotals(list)).toEqual([
      { currency: "USD", amount_minor: 2000 },
      { currency: "INR", amount_minor: 199900 },
    ]);
    expect(monthlyLine(list)).toBe("about $20 + ₹1,999 a month");
  });

  it("leaves out possible repeats", () => {
    expect(monthlyLine([plan(2000, "USD", { basis: "possible" })])).toBe("");
  });
});
