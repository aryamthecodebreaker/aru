import { describe, expect, it } from "vitest";
import { changeCount, changedPart, filledName, repeats } from "./names";

describe("changedPart", () => {
  const part = (from: string, to: string) => to.slice(...changedPart(from, to));
  it("finds what's new in the middle, at the start and at the end", () => {
    expect(part("IMG_2041.jpg", "Goa_2041.jpg")).toBe("Goa");
    expect(part("notes.txt", "notes 01.txt")).toBe(" 01");
    expect(part("a.txt", "a.md")).toBe("md");
  });
  it("is empty when text was only removed or nothing changed", () => {
    expect(part("IMG_2041.jpg", "2041.jpg")).toBe("");
    expect(part("same.txt", "same.txt")).toBe("");
  });
  it("doesn't count the same letters from both ends", () => {
    expect(part("aa", "aaa")).toBe("a");
    expect(part("aaa", "aa")).toBe("");
  });
});

describe("filledName", () => {
  const at = new Date(2026, 0, 5, 9, 7, 3);
  it("puts the date and time in", () => {
    expect(filledName("Notes $YYYY-$MM-$DD $hh$mm.md", at)).toBe("Notes 2026-01-05 0907.md");
    expect(filledName("$YY$MM$DD $USER", at)).toBe("260105 $USER");
  });
  it("leaves other names alone", () => expect(filledName("Cost in $.txt", at)).toBe("Cost in $.txt"));
});

describe("repeats", () => {
  it("ignores case and a trailing slash, keeps the first", () => {
    expect([...repeats(["C:\\bin", "C:\\Tools", "c:\\BIN\\", "", ""])]).toEqual([2]);
  });
});

describe("changeCount", () => {
  it("counts an edit once, and additions and removals each", () => {
    expect(changeCount(["a", "b"], ["a", "b"])).toBe(0);
    expect(changeCount(["a", "b"], ["a", "B"])).toBe(1);
    expect(changeCount(["a", "b"], ["a", "b", "c", "d"])).toBe(2);
    expect(changeCount(["a", "b"], ["b"])).toBe(1);
  });
  it("notices one of two equal lines going", () => expect(changeCount(["a", "a"], ["a"])).toBe(1));
});
