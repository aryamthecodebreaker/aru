import { describe, expect, it } from "vitest";
import type { ProcGroup } from "../../lib/api";
import { heat, sortGroups } from "./system";

const g = (name: string, cpu: number, mem: number, disk = 0): ProcGroup => ({
  key: name,
  name,
  exe: null,
  pids: [1],
  cpu,
  mem,
  disk,
  app: false,
  critical: false,
  restart: true,
});

describe("task manager", () => {
  it("sorts by any column, both ways", () => {
    const list = [g("b", 5, 100), g("A", 50, 10), g("c", 0.1, 1000)];
    expect(sortGroups(list, "cpu", true).map((x) => x.name)).toEqual([
      "A",
      "b",
      "c",
    ]);
    expect(sortGroups(list, "mem", true).map((x) => x.name)).toEqual([
      "c",
      "b",
      "A",
    ]);
    expect(sortGroups(list, "name", false).map((x) => x.name)).toEqual([
      "A",
      "b",
      "c",
    ]);
    expect(sortGroups(list, "name", true).map((x) => x.name)).toEqual([
      "c",
      "b",
      "A",
    ]);
  });

  it("tints busy cells in steps", () => {
    expect(heat("cpu", 0.5)).toBe(0);
    expect(heat("cpu", 30)).toBe(2);
    expect(heat("cpu", 99)).toBe(3);
    expect(heat("mem", 2e9)).toBe(2);
    expect(heat("disk", 0)).toBe(0);
  });
});
