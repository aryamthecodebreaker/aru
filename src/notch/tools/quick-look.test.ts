import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { capLines, LINE_LIMIT, PreviewView, type Preview } from "./quick-look";

it("keeps the first 6,000 lines and counts the rest, so the preview can say so", () => {
  const text = Array.from({ length: 10000 }, (_, i) => `line ${i + 1}`).join("\n");
  const { shown, total } = capLines(text);
  expect(shown).toHaveLength(LINE_LIMIT);
  expect(shown[LINE_LIMIT - 1]).toBe("line 6000");
  expect(total).toBe(10000);
});

const file = (lines: number) => "x\n".repeat(lines);
const notes = (text: string, more: Partial<Preview> = {}) => {
  const p = { kind: "text", name: "a.txt", path: "/a.txt", text, truncated: false, more_rows: false, ...more } as Preview;
  return [...renderToStaticMarkup(createElement(PreviewView, { p })).matchAll(/<p class="faint">(.*?)<\/p>/g)].map((m) => m[1]);
};

it("doesn't count the line break at the end of a file as a line", () => {
  expect(notes(file(6000))).toEqual([]);
  expect(notes(file(6001))).toEqual(["Showing the first 6,000 of 6,001 lines. Open the file to see the rest."]);
  expect(notes(file(6001).replace(/\n/g, "\r\n"))).toEqual(["Showing the first 6,000 of 6,001 lines. Open the file to see the rest."]);
});

it("gives one note, without a total it can't know, when only the start of the file was read", () => {
  expect(notes(file(10000), { truncated: true })).toEqual(["Showing the first 6,000 lines. Open the file to see the rest."]);
  expect(notes(file(10), { truncated: true })).toEqual(["Showing the first 512 KB."]);
  expect(notes("# Hi", { kind: "markdown", truncated: true })).toEqual(["Showing the first 512 KB."]);
});
