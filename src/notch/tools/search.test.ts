import { describe, expect, it } from "vitest";
import { toolScore } from "./search";

const tool = { name: "Bulk rename", words: ["rename multiple files", "batch rename"], blurb: "Find and replace" };

describe("tool search", () => {
  it("ranks titles above aliases, and phrases above scattered words", () => {
    expect(toolScore("bulk rename", tool)).toBeGreaterThan(toolScore("batch rename", tool)!);
    expect(toolScore("batch rename", tool)).toBeGreaterThan(toolScore("files rename", tool)!);
    expect(toolScore("files rename", tool)).toBeGreaterThan(0);
  });

  it("allows reversed prefixes but requires all the terms", () => {
    expect(toolScore("  FILES    ren  ", tool)).toBe(420);
    expect(toolScore("files galaxy", tool)).toBeNull();
    expect(toolScore("replace", tool)).toBeNull();
    expect(toolScore("replace", tool, true)).toBeGreaterThan(0);
    expect(toolScore("", tool)).toBe(0);
  });
});
