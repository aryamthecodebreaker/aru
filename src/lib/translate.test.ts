import { describe, expect, it } from "vitest";
import { LANGS, langOf, parseTranslate } from "./translate";

describe("translate links", () => {
  it("builds a Google Translate link with the text filled in", () => {
    const a = parseTranslate("translate good morning to tamil")!;
    expect(a.text).toBe("good morning");
    expect(a.to.name).toBe("Tamil");
    expect(a.url).toBe("https://translate.google.com/?sl=auto&tl=ta&text=good+morning&op=translate");
  });
  it("uses the last 'to <language>'", () => {
    expect(parseTranslate("translate I want to go to hindi")).toMatchObject({ text: "I want to go", to: { code: "hi" } });
  });
  it("understands from, into, quotes, short forms and the language first", () => {
    expect(parseTranslate("translate नमस्ते from hindi to english")).toMatchObject({ text: "नमस्ते", from: { code: "hi" }, to: { code: "en" } });
    expect(parseTranslate('tr "thank you" into marathi')).toMatchObject({ text: "thank you", to: { code: "mr" } });
    expect(parseTranslate("translate to bengali: where is the station")).toMatchObject({ text: "where is the station", to: { code: "bn" } });
  });
  it("keeps a leading language over a trailing phrase and leaves inner quotes alone", () => {
    expect(parseTranslate("translate to tamil: hello in english")).toMatchObject({ text: "hello in english", to: { code: "ta" } });
    expect(parseTranslate('translate "a" and "b" to tamil')).toMatchObject({ text: '"a" and "b"', to: { code: "ta" } });
  });
  it("does not read a leading phrase as a half-typed language", () => {
    expect(parseTranslate("translate to be honest in hindi")).toMatchObject({ text: "to be honest", to: { code: "hi" } });
  });
  it("does not take a target language from the next line", () => {
    expect(parseTranslate("translate hello to spanish\nworld")).toMatchObject({ text: "hello to spanish\nworld", to: { code: "en" } });
  });
  it("defaults to English and finds half-typed languages", () => {
    expect(parseTranslate("translate bonjour")!.to.code).toBe("en");
    expect(parseTranslate("translate hello to tel")!.to.name).toBe("Telugu");
    expect(parseTranslate("translate hello to tel", false)).toMatchObject({ text: "hello to tel", to: { code: "en" } });
  });
  it("ignores everything else", () => {
    expect(parseTranslate("transfer money")).toBeNull();
    expect(parseTranslate("translate")).toBeNull();
    expect(parseTranslate("time in tokyo")).toBeNull();
  });
  it("covers the Indian languages", () => {
    for (const n of ["Hindi", "Bengali", "Tamil", "Telugu", "Marathi", "Gujarati", "Kannada", "Malayalam", "Punjabi", "Odia", "Urdu", "Assamese", "Konkani", "Maithili"]) expect(langOf(n)?.name).toBe(n);
    expect(new Set(LANGS.map((l) => l.code)).size).toBe(LANGS.length);
  });
});
