import { describe, expect, it } from "vitest";
import { dayBounds, todayMoney } from "./moneytoday";

describe("todayMoney", () => {
  it("uses the preferred currency and counts the rest", () => {
    const t = todayMoney(
      [
        { currency: "INR", income_minor: 0, spent_minor: 250_000 },
        { currency: "USD", income_minor: 0, spent_minor: 2_000 },
      ],
      "INR",
    );
    expect(t).toEqual({ currency: "INR", income: 0, spent: 250_000, others: 1 });
  });

  it("falls back to the currency that had activity", () => {
    expect(todayMoney([{ currency: "USD", income_minor: 500, spent_minor: 0 }], "INR")).toEqual({ currency: "USD", income: 500, spent: 0, others: 0 });
  });

  it("a quiet day is zero in the preferred currency", () => {
    expect(todayMoney([], "EUR")).toEqual({ currency: "EUR", income: 0, spent: 0, others: 0 });
  });
});

describe("dayBounds", () => {
  it("spans local midnight to the next local midnight", () => {
    const [from, to] = dayBounds(new Date(2026, 11, 16, 14, 30).getTime());
    expect(from).toBe(new Date(2026, 11, 16).getTime() / 1000);
    expect(to).toBe(new Date(2026, 11, 17).getTime() / 1000);
  });
});
