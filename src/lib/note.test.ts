// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { findNote, linkedNote, renderNote, toggleTask } from "./note";

describe("renderNote", () => {
  it("renders Markdown", () => {
    const html = renderNote("# Hi\n\n**bold** [link](https://example.com)\n\n- [ ] todo");
    expect(html).toContain("<h1>Hi</h1>");
    expect(html).toContain("<strong>bold</strong>");
    expect(html).toContain('href="https://example.com"');
    expect(html).toContain('type="checkbox"');
  });

  it("strips scripts, handlers and javascript: links from raw HTML", () => {
    const html = renderNote(
      '<script>alert(1)</script><img src=x onerror="alert(2)"><iframe src="https://x"></iframe>' +
        '<a href="javascript:alert(3)">x</a><div style="position:fixed">s</div><svg onload="alert(4)"></svg>',
    );
    expect(html).not.toMatch(/<script|onerror|onload|<iframe|javascript:|style=/i);
    expect(html).toContain("<img");
  });

  it("links to other notes the way Obsidian writes them", () => {
    const html = renderNote("See [[Chemistry]] and [[School/Physics#Optics|the *lens* bit]]. `[[code]]`");
    expect(html).toContain('<a href="#note=Chemistry">Chemistry</a>');
    expect(html).toContain('href="#note=School%2FPhysics%23Optics">the *lens* bit</a>');
    expect(html).toContain("<code>[[code]]</code>");
    expect(renderNote('[[x"><img src=x onerror=alert(1)>]]')).not.toMatch(/<img/);
  });

  it("leaves out the properties at the top", () => {
    expect(renderNote("---\ntags: [a]\n---\n# Hi")).toBe("<h1>Hi</h1>\n");
    expect(renderNote("Hi\n\n---\n\nthere")).toContain("<hr>");
  });
});

describe("linkedNote", () => {
  it("knows notes from other links", () => {
    expect(linkedNote("#note=School%2FPhysics%23Optics")).toBe("School/Physics");
    expect(linkedNote("./My%20note.md#part")).toBe("My note");
    expect(linkedNote("https://example.com/a.md")).toBeNull();
    expect(linkedNote("#heading")).toBeNull();
    expect(linkedNote("C:/x.md")).toBeNull();
  });
  it("finds the file, nearest the top first", () => {
    const files = ["Old/Deep/Physics.md", "School/Physics.md", "Astrophysics.md"];
    expect(findNote(files, "physics")).toBe("School/Physics.md");
    expect(findNote(files, "Deep/Physics")).toBe("Old/Deep/Physics.md");
    expect(findNote(files, "Biology")).toBeNull();
  });
});

describe("toggleTask", () => {
  const note = "---\na: 1\n---\n- [ ] one\n```\n- [ ] not a task\n```\n  - [x] two\n1. [ ] three\n";
  it("switches the box that was clicked", () => {
    expect(toggleTask(note, 0)).toBe(note.replace("- [ ] one", "- [x] one"));
    expect(toggleTask(note, 1)).toBe(note.replace("- [x] two", "- [ ] two"));
    expect(toggleTask(note, 2)).toBe(note.replace("[ ] three", "[x] three"));
    expect(toggleTask(note, 3)).toBe(note);
  });
  it("matches the boxes on the page", () => {
    expect(renderNote(note).match(/type="checkbox"/g)).toHaveLength(3);
    expect(renderNote(note)).toContain("disabled");
    expect(renderNote(note, true)).not.toContain("disabled");
  });
});
