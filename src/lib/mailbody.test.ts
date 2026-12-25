import { describe, expect, it } from "vitest";
import { hasRemoteContent, mailCsp } from "./mailbody";

describe("mail body", () => {
  it("spots remote images, backgrounds and protocol-relative URLs", () => {
    expect(hasRemoteContent('<img src="https://t.example.com/open.gif">')).toBe(true);
    expect(hasRemoteContent("<img src=//t.example.com/p.png>")).toBe(true);
    expect(hasRemoteContent('<td background="http://x.example/bg.jpg">')).toBe(true);
    expect(hasRemoteContent('<div style="background:url( \'https://x.example/a.png\')">')).toBe(true);
    expect(hasRemoteContent('<img src="data:image/png;base64,AAAA"><a href="https://example.com">link</a>')).toBe(false);
    expect(hasRemoteContent("<p>plain</p>")).toBe(false);
  });

  it("spots remote resources outside a plain src", () => {
    expect(hasRemoteContent('<img srcset="a.png 1x, https://t.example.com/open.gif 2x">')).toBe(true);
    expect(hasRemoteContent('<svg><image href="https://t.example.com/a.png"/></svg>')).toBe(true);
    expect(hasRemoteContent('<svg><image xlink:href="https://t.example.com/a.png"/></svg>')).toBe(true);
    expect(hasRemoteContent('<style>@import "https://t.example.com/a.css";</style>')).toBe(true);
    expect(hasRemoteContent('<div style="background:-webkit-image-set(\'https://t.example.com/a.png\' 1x)">')).toBe(true);
  });

  it("decodes entities that hide a remote URL", () => {
    expect(hasRemoteContent('<img src="&#x68;ttps://t.example.com/open.gif">')).toBe(true);
    expect(hasRemoteContent('<img src="&#104;ttps://t.example.com/open.gif">')).toBe(true);
    expect(hasRemoteContent('<img src="https&colon;//t.example.com/open.gif">')).toBe(true);
    expect(hasRemoteContent('<a href="&#x68;ttps://example.com">link</a>')).toBe(false);
  });

  it("looks past other tags, brackets and blank space", () => {
    expect(hasRemoteContent('<image x="1" <use y="2" href = " https://t.example.com/a.svg">')).toBe(true);
    expect(hasRemoteContent("<image><a href='https://example.com'>link</a>")).toBe(false);
    expect(hasRemoteContent("<style>a{background:image-set('a.png' 1x, image-set('//t.example.com/a.png' 2x))}</style>")).toBe(true);
    expect(hasRemoteContent("<style>a{background:image-set('a.png' 1x)} /* // */</style>")).toBe(false);
    expect(hasRemoteContent("<style>@import  url( ' https://t.example.com/a.css')</style>")).toBe(true);
  });

  // Each of these once took seconds. The bound is far above what reading the
  // text once costs, and far below what trying every split of it costs.
  it("reads a hostile email once, not once per letter", () => {
    const blank = " ".repeat(100_000);
    const hostile = ["url(", "src=", "@import url(", "<image href="].map((s) => s + blank);
    hostile.push("<image ".repeat(50_000), "image-set(".repeat(50_000));
    const start = performance.now();
    for (const html of hostile) expect(hasRemoteContent(html)).toBe(false);
    expect(performance.now() - start).toBeLessThan(2000);
  });

  it("only allows remote images when asked", () => {
    expect(mailCsp(false)).toContain("img-src data: cid:;");
    expect(mailCsp(false)).not.toContain("https:");
    expect(mailCsp(true)).toContain("img-src data: cid: https: http:;");
    expect(mailCsp(true)).toContain("default-src 'none'");
  });
});
