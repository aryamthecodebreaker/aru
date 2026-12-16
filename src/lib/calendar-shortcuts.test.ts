import { describe, expect, it } from "vitest";
import { calendarShortcut } from "./calendar-shortcuts";

describe("calendar keyboard shortcuts", () => {
  it("moves between weeks and returns to today", () => {
    expect(calendarShortcut("ArrowLeft")).toBe("previous-week");
    expect(calendarShortcut("ArrowRight")).toBe("next-week");
    expect(calendarShortcut("t")).toBe("today");
    expect(calendarShortcut("T")).toBe("today");
  });

  it("ignores shortcuts while typing or using a modifier", () => {
    expect(calendarShortcut("ArrowLeft", { typing: true })).toBeNull();
    expect(calendarShortcut("t", { ctrlKey: true })).toBeNull();
    expect(calendarShortcut("t", { altKey: true })).toBeNull();
    expect(calendarShortcut("t", { metaKey: true })).toBeNull();
    expect(calendarShortcut("Escape")).toBeNull();
  });
});
