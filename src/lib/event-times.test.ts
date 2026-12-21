import { describe, expect, it } from "vitest";
import { eventLength } from "./event-times";

describe("eventLength", () => {
  it("keeps a same-day length", () => {
    expect(eventLength("2026-12-10", "09:00", "10:30")).toBe(5400);
  });
  it("counts an end before the start as the next day", () => {
    expect(eventLength("2026-12-10", "23:00", "01:00")).toBe(7200);
  });
  it("keeps a zero-length event at zero", () => {
    expect(eventLength("2026-12-10", "09:00", "09:00")).toBe(0);
  });
});
