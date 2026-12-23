import { describe, expect, it } from "vitest";
import { pasteAs } from "./pasteas";

describe("paste as", () => {
  it("cleans text", () => {
    expect(pasteAs("plain", "  hi ​ there  \nnext\t \n")).toBe("hi  there\nnext");
    expect(pasteAs("plain", "a\u200bb\ufeffc")).toBe("abc");
    expect(pasteAs("plain", "\u{1F468}\u200D\u{1F469}\u200D\u{1F467}\u200D\u{1F466} family")).toBe("\u{1F468}\u200D\u{1F469}\u200D\u{1F467}\u200D\u{1F466} family");
    expect(pasteAs("plain", "می\u200Cخواهم")).toBe("می\u200Cخواهم");
    expect(pasteAs("oneline", "a\n\n b\tc ")).toBe("a b c");
    expect(pasteAs("quotes", "“Hi” it’s — ok…")).toBe('"Hi" it\'s - ok...');
  });
  it("changes case", () => {
    expect(pasteAs("title", "the QUICK brown-fox")).toBe("The Quick Brown-Fox");
    expect(pasteAs("title", "it's a test")).toBe("It's A Test");
    expect(pasteAs("title", "don't stop")).toBe("Don't Stop");
    expect(pasteAs("title", "‘hello’ “world”")).toBe("‘Hello’ “World”");
    expect(pasteAs("sentence", "HELLO there. how ARE you? fine")).toBe("Hello there. How are you? Fine");
    expect(pasteAs("camel", "Hello big World")).toBe("helloBigWorld");
    expect(pasteAs("snake", "helloBigWorld 2")).toBe("hello_big_world_2");
    expect(pasteAs("kebab", "Hello, big World!")).toBe("hello-big-world");
  });
  it("keeps acronyms together when splitting words", () => {
    expect(pasteAs("camel", "XMLHttpRequest")).toBe("xmlHttpRequest");
    expect(pasteAs("snake", "XMLHttpRequest")).toBe("xml_http_request");
    expect(pasteAs("camel", "parseHTMLString")).toBe("parseHtmlString");
    expect(pasteAs("snake", "parseHTMLString")).toBe("parse_html_string");
    expect(pasteAs("camel", "IDCard")).toBe("idCard");
    expect(pasteAs("snake", "PDFs and userIDs")).toBe("pdfs_and_user_ids");
    expect(pasteAs("snake", "getURLsFor HTTPServer")).toBe("get_urls_for_http_server");
    expect(pasteAs("kebab", "IDCard")).toBe("id-card");
  });
  it("works on lines", () => {
    expect(pasteAs("sort", "b\na10\na2")).toBe("a2\na10\nb");
    expect(pasteAs("sort", "b\n\na\n")).toBe("a\nb\n\n");
    expect(pasteAs("dedupe", "a\r\nb\na")).toBe("a\nb");
    expect(pasteAs("noblank", "a\n\n  \nb")).toBe("a\nb");
    expect(pasteAs("list", "• one\n\ntwo")).toBe("- one\n- two");
  });
  it("handles code formats", () => {
    expect(pasteAs("json", '{"a":[1,2]}')).toBe('{\n  "a": [\n    1,\n    2\n  ]\n}');
    expect(pasteAs("jsonmin", '{ "a" : 1 }')).toBe('{"a":1}');
    expect(() => pasteAs("json", "{nope")).toThrow(/valid JSON/);
    expect(pasteAs("urlenc", "a b&c")).toBe("a%20b%26c");
    expect(pasteAs("urldec", "a+b%26c")).toBe("a b&c");
    expect(pasteAs("b64", "héllo")).toBe("aMOpbGxv");
    expect(pasteAs("b64dec", "aMOpbGxv")).toBe("héllo");
    expect(() => pasteAs("b64dec", "!!!")).toThrow(/Base64/);
  });
  it("encodes and round-trips large Base64 inputs including non-ASCII", () => {
    const largeAscii = "a".repeat(1_048_576);
    const encodedAscii = pasteAs("b64", largeAscii);
    expect(pasteAs("b64dec", encodedAscii)).toBe(largeAscii);

    const largeUnicode = "héllo ✓\n".repeat(150_000);
    const encodedUnicode = pasteAs("b64", largeUnicode);
    expect(pasteAs("b64dec", encodedUnicode)).toBe(largeUnicode);
  });
});
