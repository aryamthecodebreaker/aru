import { expect, it } from "vitest";
import { titleOf } from "./cloud-tasks";

it("names a task by its first line, short enough for a row", () => {
  expect(titleOf("\n  Fix the login bug\nIt fails on Safari")).toBe("Fix the login bug");
  expect(titleOf("x".repeat(200))).toHaveLength(80);
});
