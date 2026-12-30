import { describe, expect, it } from "vitest";
import type { CalEvent } from "../../lib/api";
import { addDays, startOfDay } from "../../lib/format";
import { groupByDay } from "./google";

const event = (id: string, startMs: number, endMs: number) =>
  ({ id, title: id, start: Math.floor(startMs / 1000), end: Math.floor(endMs / 1000) }) as CalEvent;

describe("groupByDay", () => {
  it("groups an ongoing event that started two days ago under today", () => {
    const today = startOfDay(new Date(2026, 11, 30, 12, 0).getTime());
    const twoDaysAgo = addDays(today, -2);
    const tomorrow = addDays(today, 1);

    const conference = event("conference", twoDaysAgo, today + 6 * 3600_000);
    const standup = event("standup", today + 9 * 3600_000, today + 10 * 3600_000);
    const demo = event("demo", tomorrow + 10 * 3600_000, tomorrow + 11 * 3600_000);

    const groups = groupByDay([conference, standup, demo], today);

    expect(groups.map(([day, list]) => [day, list.map((e) => e.id)])).toEqual([
      [today, ["conference", "standup"]],
      [tomorrow, ["demo"]],
    ]);
  });
});
