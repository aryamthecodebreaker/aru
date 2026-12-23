/** "Paste as": turn copied text into another shape. Each returns the new
 *  text, or throws an Error with a plain reason (bad JSON, bad Base64). */

export type PasteAs = { id: string; label: string; group: "Text" | "Case" | "Lines" | "Code"; run: (s: string) => string };

const words = (s: string) =>
  s
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    // XMLHttp is XML Http, but PDFs and IDs are one word.
    .replace(/([A-Z]+)([A-Z](?!s(?![a-z]))[a-z])/g, "$1 $2")
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);

const lines = (s: string) => s.replace(/\r\n?/g, "\n").split("\n");

/** Sorted, with the empty lines kept but moved to the end. */
const sortLines = (s: string) => {
  const all = lines(s);
  const full = all.filter((l) => l.trim());
  full.sort((a, b) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" }));
  return [...full, ...all.filter((l) => !l.trim())].join("\n");
};

export const PASTE_AS: PasteAs[] = [
  { id: "plain", label: "Plain text", group: "Text", run: (s) => lines(s).map((l) => l.replace(/[ \t]+$/, "")).join("\n").replace(/[\u200b\ufeff]/g, "").trim() },
  { id: "oneline", label: "One line", group: "Text", run: (s) => s.replace(/\s+/g, " ").trim() },
  { id: "quotes", label: "Straight quotes", group: "Text", run: (s) => s.replace(/[‘’‚′]/g, "'").replace(/[“”„″]/g, '"').replace(/…/g, "...").replace(/[–—]/g, "-") },
  { id: "upper", label: "UPPER CASE", group: "Case", run: (s) => s.toUpperCase() },
  { id: "lower", label: "lower case", group: "Case", run: (s) => s.toLowerCase() },
  { id: "title", label: "Title Case", group: "Case", run: (s) => s.toLowerCase().replace(/(^|[\s\-(\["“‘]|(?<![\p{L}\p{N}])['’])(\p{L})/gu, (_, a: string, b: string) => a + b.toUpperCase()) },
  { id: "sentence", label: "Sentence case", group: "Case", run: (s) => s.toLowerCase().replace(/(^\s*|[.!?]\s+)(\p{L})/gu, (_, a: string, b: string) => a + b.toUpperCase()) },
  { id: "camel", label: "camelCase", group: "Case", run: (s) => words(s).map((w, i) => (i ? w[0].toUpperCase() + w.slice(1).toLowerCase() : w.toLowerCase())).join("") },
  { id: "snake", label: "snake_case", group: "Case", run: (s) => words(s).map((w) => w.toLowerCase()).join("_") },
  { id: "kebab", label: "kebab-case", group: "Case", run: (s) => words(s).map((w) => w.toLowerCase()).join("-") },
  { id: "sort", label: "Sort lines", group: "Lines", run: sortLines },
  { id: "dedupe", label: "Remove repeated lines", group: "Lines", run: (s) => [...new Set(lines(s))].join("\n") },
  { id: "noblank", label: "Remove empty lines", group: "Lines", run: (s) => lines(s).filter((l) => l.trim()).join("\n") },
  { id: "list", label: "Bulleted list", group: "Lines", run: (s) => lines(s).filter((l) => l.trim()).map((l) => `- ${l.trim().replace(/^[-*•]\s*/, "")}`).join("\n") },
  { id: "json", label: "Tidy JSON", group: "Code", run: (s) => JSON.stringify(parseJson(s), null, 2) },
  { id: "jsonmin", label: "Minified JSON", group: "Code", run: (s) => JSON.stringify(parseJson(s)) },
  { id: "urlenc", label: "URL-encoded", group: "Code", run: (s) => encodeURIComponent(s) },
  { id: "urldec", label: "URL-decoded", group: "Code", run: (s) => tryOr(() => decodeURIComponent(s.replace(/\+/g, " ")), "That isn't URL-encoded text.") },
  { id: "b64", label: "Base64", group: "Code", run: encodeBase64 },
  { id: "b64dec", label: "From Base64", group: "Code", run: (s) => tryOr(() => new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(atob(s.trim().replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0))), "That isn't Base64 text.") },
];

function encodeBase64(s: string): string {
  const bytes = new TextEncoder().encode(s);
  const CHUNK_SIZE = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += CHUNK_SIZE) {
    binary += String.fromCharCode(...bytes.subarray(i, i + CHUNK_SIZE));
  }
  return btoa(binary);
}

function tryOr(f: () => string, why: string): string {
  try {
    return f();
  } catch {
    throw new Error(why);
  }
}

function parseJson(s: string): unknown {
  try {
    return JSON.parse(s.trim());
  } catch (e) {
    throw new Error(`That isn't valid JSON (${(e as Error).message.replace(/^JSON\.parse: /, "")}).`);
  }
}

export const pasteAs = (id: string, s: string) => {
  const t = PASTE_AS.find((p) => p.id === id);
  if (!t) throw new Error(`No "${id}" format`);
  return t.run(s);
};
