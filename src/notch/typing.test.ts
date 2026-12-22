import { describe, expect, it } from "vitest";
import { isTextBox } from "./typing";

describe("isTextBox", () => {
  it("is anything you type in", () => {
    expect(isTextBox("INPUT", "text", false)).toBe(true);
    expect(isTextBox("INPUT", "number", false)).toBe(true);
    expect(isTextBox("TEXTAREA", "textarea", false)).toBe(true);
    expect(isTextBox("DIV", "", true)).toBe(true);
  });
  it("isn't a button, slider or switch", () => {
    expect(isTextBox("INPUT", "range", false)).toBe(false);
    expect(isTextBox("INPUT", "checkbox", false)).toBe(false);
    expect(isTextBox("BUTTON", "submit", false)).toBe(false);
  });
});
