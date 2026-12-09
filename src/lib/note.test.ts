// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderNote } from "./note";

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
});
