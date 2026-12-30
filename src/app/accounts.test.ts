
import { describe, expect, it } from "vitest";
import {
  googleFor,
  isGmailAddress,
  looksLikeGoogleAppPassword,
} from "./AddAccount";
import { consoleFor } from "./GoogleSignIn";


describe("looksLikeGoogleAppPassword", () => {
  // TypeScript detects Google app passwords in the account setup UI.
  // Rust detects clipboard app passwords and also supports Apple's dashed format.
  // Google password recognition intentionally differs: TypeScript accepts any
  // letter casing and grouping, while Rust accepts lowercase letters only,
  // either together or in four groups of four.
  it.each([
    ["four groups of four lowercase letters", "abcd efgh ijkl mnop", true],
    ["sixteen lowercase letters together", "abcdefghijklmnop", true],
    ["uppercase letters", "ABCD EFGH IJKL MNOP", true],
    ["mixed-case letters", "AbCdEfGhIjKlMnOp", true],
    ["arbitrary grouping", "abcdefgh ijklmnop", true],
    ["Apple dashed format", "abcd-efgh-ijkl-mnop", false],
    ["fifteen letters", "abcdefghijklmno", false],
    ["seventeen letters", "abcdefghijklmnopq", false],
    ["digits", "abcd efgh ijkl mno1", false],
    ["ordinary password", "hunter2", false],
    ["empty input", "", false],
  ])("handles %s", (_description, input, expected) => {
    expect(looksLikeGoogleAppPassword(input)).toBe(expected);
  });

  it("removes invisible characters and quotes", () => {
    expect(looksLikeGoogleAppPassword("abcd\u00A0efgh ijkl mnop")).toBe(true);
    expect(looksLikeGoogleAppPassword("abcd\u200Befgh ijkl mnop")).toBe(true);
    expect(looksLikeGoogleAppPassword('"abcdefghijklmnop"')).toBe(true);
    expect(looksLikeGoogleAppPassword("“abcdefghijklmnop”")).toBe(true);
  });
});


describe("isGmailAddress", () => {
  it("recognizes Gmail and Google Mail addresses", () => {
    expect(isGmailAddress("sam@gmail.com")).toBe(true);
    expect(isGmailAddress("Sam@GoogleMail.com ")).toBe(true);
  });

  it("rejects other or misleading addresses", () => {
    expect(isGmailAddress("sam@gmail.com.evil.example")).toBe(false);
    expect(isGmailAddress("sam@example.com")).toBe(false);
  });
});

describe("googleFor", () => {
  it("adds an encoded authuser for a valid email", () => {
    expect(googleFor("https://google.com", "a+b@example.com"))
      .toBe("https://google.com?authuser=a%2Bb%40example.com");
  });

  it("leaves the URL unchanged for an invalid email", () => {
    expect(googleFor("https://google.com", "not-an-email"))
      .toBe("https://google.com");
  });
});

describe("consoleFor", () => {
  it("adds authuser using ? when the URL has no query", () => {
    expect(consoleFor("https://console.google.com", "a+b@example.com"))
      .toBe("https://console.google.com?authuser=a%2Bb%40example.com");
  });

  it("adds authuser using & when the URL already has a query", () => {
    expect(consoleFor("https://console.google.com?tab=1", "a+b@example.com"))
      .toBe("https://console.google.com?tab=1&authuser=a%2Bb%40example.com");
  });

  it("leaves the URL unchanged for an invalid email", () => {
    expect(consoleFor("https://console.google.com", "invalid"))
      .toBe("https://console.google.com");
  });
});
