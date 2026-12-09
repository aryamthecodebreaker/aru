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

  it("only allows remote images when asked", () => {
    expect(mailCsp(false)).toContain("img-src data: cid:;");
    expect(mailCsp(false)).not.toContain("https:");
    expect(mailCsp(true)).toContain("img-src data: cid: https: http:;");
    expect(mailCsp(true)).toContain("default-src 'none'");
  });
});
