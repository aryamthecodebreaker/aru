// "translate hello to tamil": Aru has no translator of its own (no AI, no
// keys, no servers), so this only builds a link that opens a translate
// website in the user's browser with the text filled in. Pure functions.

export type Lang = { code: string; name: string; words?: string[] };

/** Indian languages first (the ones people here ask for most), then the world's big ones. Codes are Google Translate's. */
export const LANGS: Lang[] = [
  { code: "hi", name: "Hindi", words: ["hindi", "हिंदी", "हिन्दी"] },
  { code: "bn", name: "Bengali", words: ["bangla", "বাংলা"] },
  { code: "ta", name: "Tamil", words: ["தமிழ்"] },
  { code: "te", name: "Telugu", words: ["తెలుగు"] },
  { code: "mr", name: "Marathi", words: ["मराठी"] },
  { code: "gu", name: "Gujarati", words: ["ગુજરાતી"] },
  { code: "kn", name: "Kannada", words: ["ಕನ್ನಡ"] },
  { code: "ml", name: "Malayalam", words: ["മലയാളം"] },
  { code: "pa", name: "Punjabi", words: ["panjabi", "ਪੰਜਾਬੀ"] },
  { code: "or", name: "Odia", words: ["oriya", "ଓଡ଼ିଆ"] },
  { code: "ur", name: "Urdu", words: ["اردو"] },
  { code: "as", name: "Assamese" },
  { code: "ne", name: "Nepali" },
  { code: "sa", name: "Sanskrit" },
  { code: "sd", name: "Sindhi" },
  { code: "mai", name: "Maithili" },
  { code: "gom", name: "Konkani" },
  { code: "doi", name: "Dogri" },
  { code: "bho", name: "Bhojpuri" },
  { code: "mni-Mtei", name: "Manipuri", words: ["meitei", "meiteilon"] },
  { code: "en", name: "English" },
  { code: "es", name: "Spanish", words: ["español", "espanol"] },
  { code: "fr", name: "French", words: ["français", "francais"] },
  { code: "de", name: "German", words: ["deutsch"] },
  { code: "it", name: "Italian" },
  { code: "pt", name: "Portuguese" },
  { code: "ru", name: "Russian" },
  { code: "ja", name: "Japanese" },
  { code: "ko", name: "Korean" },
  { code: "zh-CN", name: "Chinese", words: ["mandarin", "chinese simplified"] },
  { code: "zh-TW", name: "Chinese (Traditional)", words: ["traditional chinese", "taiwanese"] },
  { code: "ar", name: "Arabic" },
  { code: "fa", name: "Persian", words: ["farsi"] },
  { code: "tr", name: "Turkish" },
  { code: "nl", name: "Dutch" },
  { code: "pl", name: "Polish" },
  { code: "sv", name: "Swedish" },
  { code: "el", name: "Greek" },
  { code: "uk", name: "Ukrainian" },
  { code: "iw", name: "Hebrew" },
  { code: "id", name: "Indonesian" },
  { code: "ms", name: "Malay" },
  { code: "th", name: "Thai" },
  { code: "vi", name: "Vietnamese" },
  { code: "tl", name: "Filipino", words: ["tagalog"] },
  { code: "sw", name: "Swahili" },
  { code: "si", name: "Sinhala", words: ["sinhalese"] },
];

const norm = (s: string) => s.trim().toLowerCase().replace(/\s+/g, " ");

/** "tamil", "Tam" (while typing), "தமிழ்" -> Tamil. Exact names first, then the first prefix match. */
export function langOf(s: string, prefix = false): Lang | null {
  const w = norm(s);
  if (!w) return null;
  const exact = LANGS.find((l) => norm(l.name) === w || l.code.toLowerCase() === w || l.words?.includes(w));
  if (exact || !prefix || w.length < 2) return exact ?? null;
  return LANGS.find((l) => norm(l.name).startsWith(w) || l.words?.some((x) => x.startsWith(w))) ?? null;
}

export type TranslateAsk = { text: string; to: Lang; from: Lang | null; url: string };

export function translateUrl(text: string, to: Lang, from: Lang | null = null): string {
  const q = new URLSearchParams({ sl: from?.code ?? "auto", tl: to.code, text, op: "translate" });
  return `https://translate.google.com/?${q.toString()}`;
}

/** Remove one pair of matching outer quotes, but only when it wraps the whole text. */
function stripQuotes(s: string): string {
  for (const [open, close] of [["\"", "\""], ["'", "'"], ["“", "”"]] as const) {
    if (!s.startsWith(open) || !s.endsWith(close) || s.length <= open.length + close.length) continue;
    const inner = s.slice(open.length, s.length - close.length);
    if (!inner.includes(open) && !inner.includes(close)) return inner;
  }
  return s;
}

/** "translate good morning to tamil", "tr thank you into hindi",
 *  "translate नमस्ते from hindi to english", "translate bonjour" (to English).
 *  `typing`: accept a half-typed language ("to tam") for live suggestions. */
export function parseTranslate(src: string, typing = true): TranslateAsk | null {
  const m = /^(?:translate|tr)\s+(.+)$/is.exec(src.trim());
  if (!m) return null;
  let body = m[1].trim();
  let to: Lang | null = null;
  let from: Lang | null = null;
  // "translate to hindi: hello" comes first: the text may itself end in "in english".
  const lead = /^(?:to|into)\s+([^\s:]+)\s*:?\s+(.+)$/is.exec(body);
  const leadLang = lead ? langOf(lead[1], typing) : null;
  if (lead && leadLang) {
    to = leadLang;
    body = lead[2].trim();
  } else {
    // The last "to <language>" wins: "translate I want to go to tamil".
    const tail = /^(.*)\s+(?:to|into|in)\s+(\S[^\n\r]*?)\s*$/i.exec(body);
    if (tail) {
      to = langOf(tail[2], typing);
      if (to) body = tail[1].trim();
    }
  }
  const src2 = /^(.*)\s+from\s+(\S.*?)\s*$/is.exec(body);
  if (src2) {
    const f = langOf(src2[2]);
    if (f) {
      from = f;
      body = src2[1].trim();
    }
  }
  body = stripQuotes(body).trim();
  if (!body || body.length > 2000) return null;
  to ??= langOf("en");
  return { text: body, to: to!, from, url: translateUrl(body, to!, from) };
}
