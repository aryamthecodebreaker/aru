import { expect, it } from "vitest";
import { capLines, LINE_LIMIT } from "./quick-look";

it("keeps the first 6,000 lines and counts the rest, so the preview can say so", () => {
  const text = Array.from({ length: 10000 }, (_, i) => `line ${i + 1}`).join("\n");
  const { shown, total } = capLines(text);
  expect(shown).toHaveLength(LINE_LIMIT);
  expect(shown[LINE_LIMIT - 1]).toBe("line 6000");
  expect(total).toBe(10000);
});
