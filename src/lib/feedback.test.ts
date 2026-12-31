import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { aboutLine, formLink, githubLink } from "./feedback";

const FORM = { url: "https://docs.google.com/forms/d/e/made-up/viewform", words: "entry.1" };
const TEXT = "It froze & I lost 50% of my note?\nTwice #fun";

describe("feedback", () => {
  it("fills in the form with exactly what was typed and the line about Aru", () => {
    const { url, left } = formLink(TEXT, aboutLine("0.3.48", "Windows"), FORM);
    const q = new URL(url).searchParams;
    expect(left).toBe(false);
    expect([...q.keys()].sort()).toEqual(["entry.1", "usp"]);
    expect(q.get("entry.1")).toBe(`${TEXT}\n\n(Aru 0.3.48 on Windows)`);
  });

  it("fills in the bug report on GitHub, whose fields have these ids", () => {
    const q = new URL(githubLink(TEXT, "0.3.48", "Windows").url).searchParams;
    expect(q.get("what")).toBe(TEXT);
    const template = readFileSync(`.github/ISSUE_TEMPLATE/${q.get("template")}`, "utf8");
    for (const id of ["what", "version", "system"]) {
      expect(q.has(id)).toBe(true);
      expect(template).toMatch(new RegExp(`id: ${id}\\r?\\n`));
    }
  });

  it("leaves words out of a link too long to open, instead of cutting them", () => {
    // Hindi takes nine characters of a link for each letter.
    for (const { url, left } of [formLink("क".repeat(400), "Aru on Linux", FORM), githubLink("a".repeat(3000), undefined, "Linux")]) {
      expect(left).toBe(true);
      expect(url.length).toBeLessThan(300);
      expect(url).not.toMatch(/entry\.1=|what=/);
    }
  });
});
