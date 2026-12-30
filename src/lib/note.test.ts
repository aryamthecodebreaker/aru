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

describe("links between notes", () => {
  it("tells names apart by capitals, then falls back", () => {
    expect(findNote(["foo.md", "Foo.md"], "Foo")).toBe("Foo.md");
    expect(findNote(["foo.md", "Foo.md"], "foo")).toBe("foo.md");
    expect(findNote(["Foo.md"], "FOO")).toBe("Foo.md");
  });

  it("reads a web-style path", () => {
    expect(linkedNote("Budget%23Q1.md")).toBe("Budget#Q1");
    expect(linkedNote("Plan.md?view=read")).toBe("Plan");
    expect(linkedNote("Plan.md#Part%20two")).toBe("Plan");
  });

  it("follows a path from the note it is in", () => {
    const files = ["Budget.md", "Work/Budget.md", "Work/Today.md", "Work/Old/Plan.md"];
    expect(findNote(files, "../Budget", "Work/Today.md")).toBe("Budget.md");
    expect(findNote(files, "Budget", "Work/Today.md")).toBe("Work/Budget.md");
    expect(findNote(files, "Budget")).toBe("Budget.md");
    expect(findNote(files, "../../Plan", "Today.md")).toBe("Work/Old/Plan.md");
  });
});

it("ticks the task after a quoted code sample", () => {
  const text = "> ~~~\n> - [ ] example\n> ~~~\n\n- [ ] real";
  expect(renderNote(text).match(/type="checkbox"/g)).toHaveLength(1);
  expect(toggleTask(text, 0)).toBe(text.replace("[ ] real", "[x] real"));
});

it("shows web pictures on request and keeps data pictures and links", () => {
  const note = '![one](https://example.com/a)\n\n<picture><source srcset="//example.com/b 2x"><img src="http://example.com/c"></picture>' +
    '\n\n<img src="data:image/png;base64,AA==" srcset="local 1x, https&#58;//example.com/d 2x">\n\n[site](https://example.com/) [[Plan]]\n\n- [ ] task';
  const hidden = renderNote(note, true);
  expect(hidden).not.toMatch(/srcset|example\.com\/[abcd]/);
  expect(hidden).toContain("data:image/png;base64,AA==");
  expect(hidden).toContain('href="https://example.com/"');
  expect(hidden).toContain("#note=Plan");
  expect(hidden).toContain('type="checkbox"');
  const shown = renderNote(note, true, true);
  for (const name of ["a", "b", "c", "d"]) expect(shown).toContain("example.com/" + name);
});

it("hides a web picture behind a control character in a list of sizes", () => {
  expect(renderNote('<img srcset="local 1x, \u0001https://example.com/e 2x">')).not.toContain("example.com");
});

it("ticks the right task around code samples in and out of quotes", () => {
  for (const text of ["> ```\n> [ ] code\n\n- [ ] real", "```\n> ```\n- [ ] code\n```\n\n- [ ] real"]) {
    expect(renderNote(text).match(/type="checkbox"/g)).toHaveLength(1);
    expect(toggleTask(text, 0)).toBe(text.replace("[ ] real", "[x] real"));
  }
});

it("asks for the web pictures of a note over https", () => {
  const src = (img: string) => /src(?:set)?="([^"]*)"/.exec(renderNote(img, false, true))?.[1];
  expect(src("![a](http://example.com/a.png)")).toBe("https://example.com/a.png");
  expect(src('<img src=" HTTP://example.com/a?u=http://b.example/">')).toBe("https://example.com/a?u=http://b.example/");
  expect(src('<img src="//example.com/a">')).toBe("https://example.com/a");
  for (const same of ["https://example.com/a", "data:image/png;base64,//8A", "pics/a.png", "/a.png"]) expect(src(`<img src="${same}">`)).toBe(same);
  expect(src('<img srcset="http://example.com/a,http://b 1x, //example.com/c 2x,http://example.com/d, data:image/png;base64,//8A 3x">')).toBe(
    "https://example.com/a,http://b 1x, https://example.com/c 2x,https://example.com/d, data:image/png;base64,//8A 3x",
  );
  // A long run of commas must not hang the window.
  const commas = ",".repeat(100_000);
  expect(src(`<img srcset="${commas}">`)).toBe(commas);
  // Links are left as written: a site may only answer over http.
  expect(renderNote("[a](http://example.com/)", false, true)).toContain('href="http://example.com/"');
});

it("ticks only rendered tasks around indented examples and comments", () => {
  const cases = [
    "How to write a task:\n\n    - [ ] example\n\nMine:\n\n- [ ] first\n- [ ] second",
    "<!--\n- [ ] example\n-->\n\n- [ ] first\n- [ ] second",
    "> <!--\n> - [ ] example\n> -->\n> - [ ] first\n> - [ ] second",
    "- list\n\n      - [ ] example\n\n  - [ ] first\n- [ ] second",
    "> quote\nlazy continuation\n\n> - [ ] first\n> - [ ] second",
    "- list\n\t- [ ] first\n\t- [ ] second",
    "---\r\na: 1\r\n---\r\n    - [ ] example\r\n\r\n- [ ] first\r\n- [ ] second",
  ];
  for (const text of cases) {
    expect(renderNote(text).match(/type="checkbox"/g)).toHaveLength(2);
    expect(toggleTask(text, 0)).toBe(text.replace("[ ] first", "[x] first"));
    expect(toggleTask(text, 1)).toBe(text.replace("[ ] second", "[x] second"));
    expect(toggleTask(text, 2)).toBe(text);
  }
});

it("does not edit a task when its source line is ambiguous", () => {
  const text = "- - [ ] nested\n- [ ] other";
  expect(renderNote(text).match(/type="checkbox"/g)).toHaveLength(2);
  expect(toggleTask(text, 0)).toBe(text);
  expect(toggleTask(text, 1)).toBe(text);
});
