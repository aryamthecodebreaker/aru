/** "Paste as": turn copied text into another shape. Each returns the new
 *  text, or throws an Error with a plain reason (bad JSON, bad Base64). */

export type PasteAs = { id: string; label: string; group: "Text" | "Case" | "Lines" | "Code"; run: (s: string) => string };

/** Marks (vowel signs, accents) belong to the letter before them, and an
 *  invisible joiner to the letters around it. */
const words = (s: string) =>
  s
    .replace(/([\p{Ll}\p{N}]\p{M}*)(\p{Lu})/gu, "$1 $2")
    // XMLHttp is XML Http, but PDFs and IDs are one word.
    .replace(/((?:\p{Lu}\p{M}*)+)(\p{Lu}\p{M}*(?!s(?!\p{Ll}))\p{Ll})/gu, "$1 $2")
    .match(/[\p{L}\p{N}](?:[\p{L}\p{M}\p{N}]|[\u200c\u200d](?=\p{L}))*/gu) ?? [];

/** First letter big, the rest small. By code point: some letters take two units. */
const capital = (w: string) => {
  const [first = "", ...rest] = w;
  return first.toUpperCase() + rest.join("").toLowerCase();
};

const lines = (s: string) => s.replace(/\r\n?/g, "\n").split("\n");

/** Sorted, with the empty lines kept but moved to the end. */
const sortLines = (s: string) => {
  const all = lines(s);
  const full = all.filter((l) => l.trim());
  full.sort((a, b) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" }));
  return [...full, ...all.filter((l) => !l.trim())].join("\n");
};

/** Keeps the first copy of each line, as it was. Empty lines stay where they
 *  are, and trailing spaces or tabs don't make a line different. */
const dedupeLines = (s: string) => {
  const seen = new Set<string>();
  return lines(s)
    .filter((l) => {
      if (!l.trim()) return true;
      const key = l.replace(/[ \t]+$/, "");
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .join("\n");
};

export const PASTE_AS: PasteAs[] = [
  { id: "plain", label: "Plain text", group: "Text", run: (s) => lines(s).map((l) => l.replace(/[ \t]+$/, "")).join("\n").replace(/[\u200b\ufeff]/g, "").trim() },
  { id: "oneline", label: "One line", group: "Text", run: (s) => s.replace(/\s+/g, " ").trim() },
  { id: "quotes", label: "Straight quotes", group: "Text", run: (s) => s.replace(/[‘’‚′]/g, "'").replace(/[“”„″]/g, '"').replace(/…/g, "...").replace(/[–—]/g, "-") },
  { id: "upper", label: "UPPER CASE", group: "Case", run: (s) => s.toUpperCase() },
  { id: "lower", label: "lower case", group: "Case", run: (s) => s.toLowerCase() },
  { id: "title", label: "Title Case", group: "Case", run: (s) => s.toLowerCase().replace(/(^|[\s\-(\["“‘]|(?<![\p{L}\p{N}])['’])(\p{L})/gu, (_, a: string, b: string) => a + b.toUpperCase()) },
  { id: "sentence", label: "Sentence case", group: "Case", run: (s) => s.toLowerCase().replace(/(^\s*["'“‘«([¿¡]*|[.!?]["'”’»)\]]*\s+["'“‘«([¿¡]*)(\p{L})/gu, (_, a: string, b: string) => a + b.toUpperCase()) },
  { id: "camel", label: "camelCase", group: "Case", run: (s) => words(s).map((w, i) => (i ? capital(w) : w.toLowerCase())).join("") },
  { id: "snake", label: "snake_case", group: "Case", run: (s) => words(s).map((w) => w.toLowerCase()).join("_") },
  { id: "kebab", label: "kebab-case", group: "Case", run: (s) => words(s).map((w) => w.toLowerCase()).join("-") },
  { id: "sort", label: "Sort lines", group: "Lines", run: sortLines },
  { id: "dedupe", label: "Remove repeated lines", group: "Lines", run: dedupeLines },
  { id: "noblank", label: "Remove empty lines", group: "Lines", run: (s) => lines(s).filter((l) => l.trim()).join("\n") },
  { id: "list", label: "Bulleted list", group: "Lines", run: (s) => lines(s).filter((l) => l.trim()).map((l) => `- ${l.trim().replace(/^(?:[-*](?:\s+|$)|•\s*)/, "")}`).join("\n") },
  { id: "json", label: "Tidy JSON", group: "Code", run: (s) => layJson(s, true) },
  { id: "jsonmin", label: "Minified JSON", group: "Code", run: (s) => layJson(s, false) },
  { id: "urlenc", label: "URL-encoded", group: "Code", run: (s) => encodeURIComponent(s) },
  { id: "urldec", label: "URL-decoded", group: "Code", run: (s) => tryOr(() => decodeURIComponent(s.replace(/\+/g, " ")), "That isn't URL-encoded text.") },
  { id: "b64", label: "Base64", group: "Code", run: encodeBase64 },
  { id: "b64dec", label: "From Base64", group: "Code", run: (s) => tryOr(() => new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(Uint8Array.from(atob(s.trim().replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0))), "That isn't Base64 text.") },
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

/** JSON laid out again from its own words, so a long id or 1e400 keeps every
 *  digit. Going through JavaScript's numbers would change them. */
function layJson(s: string, tidy: boolean): string {
  checkJson(s);
  const toks = s.match(/"(?:[^"\\]|\\.)*"|[{}[\],:]|[^\s{}[\],:"]+/g) ?? [];
  let out = "";
  let depth = 0;
  const line = () => (tidy ? `\n${"  ".repeat(depth)}` : "");
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i];
    if (t === "{" || t === "[") {
      if (toks[i + 1] === "}" || toks[i + 1] === "]") out += t + toks[++i];
      else {
        depth++;
        out += t + line();
      }
    } else if (t === "}" || t === "]") {
      depth--;
      out += line() + t;
    } else if (t === ",") out += t + line();
    else if (t === ":") out += tidy ? ": " : ":";
    else out += t[0] === '"' ? JSON.stringify(JSON.parse(t)) : t;
  }
  return out;
}

function checkJson(s: string): void {
  try {
    JSON.parse(s.trim());
  } catch (e) {
    throw new Error(`That isn't valid JSON (${(e as Error).message.replace(/^JSON\.parse: /, "")}).`);
  }
}

export const pasteAs = (id: string, s: string) => {
  const t = PASTE_AS.find((p) => p.id === id);
  if (!t) throw new Error(`No "${id}" format`);
  return t.run(s);
};
