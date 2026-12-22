// Ranking for the command bar. Higher is better; null means no match.
//
// Order of preference: the whole text, then a prefix of the text, then a
// prefix of one of its words ("code" in "Visual Studio Code"), then the
// initials ("vsc"), then the letters in order anywhere ("vscd").

const norm = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "");

export function fuzzy(query: string, text: string): number | null {
  const q = norm(query.trim());
  if (!q) return 0;
  const t = norm(text);
  if (t === q) return 1000;
  if (t.startsWith(q)) return 900 - Math.min(t.length - q.length, 100);
  const words = t.split(/[^a-z0-9]+/).filter(Boolean);
  const wi = words.findIndex((w) => w.startsWith(q));
  if (wi >= 0) return 700 - wi * 10 - Math.min(t.length, 100) / 10;
  if (t.includes(q)) return 500 - t.indexOf(q);
  const initials = words.map((w) => w[0]).join("");
  if (q.length >= 2 && initials.startsWith(q)) return 450;
  // Letters in order, scored by how tightly they sit together.
  let i = 0;
  let gaps = 0;
  let last = -1;
  for (let k = 0; k < t.length && i < q.length; k++) {
    if (t[k] === q[i]) {
      if (last >= 0) gaps += k - last - 1;
      last = k;
      i++;
    }
  }
  if (i < q.length || q.length < 2) return null;
  return Math.max(1, SCATTERED - gaps * 5);
}

/** The most a match of scattered letters can score ("cal" in "Pick a colour"). */
const SCATTERED = 300;

/** Scattered-letter matches are only a guess, so they go when anything in the
 *  list really matches. Items with no `match` (answers, the web) always stay. */
export function dropGuesses<T extends { match?: number }>(items: T[]): T[] {
  const real = (it: T) => it.match != null && it.match > SCATTERED;
  return items.some(real) ? items.filter((it) => it.match == null || real(it)) : items;
}

/** The best score over several texts (a title and its keywords). */
export function fuzzyAny(query: string, texts: string[]): number | null {
  let best: number | null = null;
  for (const t of texts) {
    const s = fuzzy(query, t);
    if (s != null && (best == null || s > best)) best = s;
  }
  return best;
}

/** "25m", "1h 30m", "90s", "10 min", "1.5h" -> seconds. Null for anything
 *  else, and for zero or more than a day. */
export function parseDuration(src: string): number | null {
  const text = src
    .trim()
    .toLowerCase()
    .replace(/\bhalf an hour\b/, "30m")
    .replace(/\ban hour\b/, "1h")
    // "1h 30" is an hour and a half.
    .replace(/(\d\s*h(?:rs?|ours?)?)\s*(\d{1,2})$/, "$1 $2m");
  if (!text) return null;
  const re = /(\d+(?:\.\d+)?)\s*(h|hr|hrs|hour|hours|m|min|mins|minute|minutes|s|sec|secs|second|seconds)(?![a-z])/g;
  let total = 0;
  let found = false;
  for (const m of text.matchAll(re)) {
    const n = Number(m[1]);
    const u = m[2][0];
    total += u === "h" ? n * 3600 : u === "m" ? n * 60 : n;
    found = true;
  }
  // Everything but spaces must have been part of a duration.
  if (!found || text.replace(re, "").trim() !== "") return null;
  const secs = Math.round(total);
  return secs > 0 && secs <= 86_400 ? secs : null;
}

/** "timer 10m tea", "10m tea", "25m", "set a timer for 5 minutes", "remind me
 *  to stretch in half an hour" -> a timer; null if it isn't one. */
export function parseTimer(src: string): { secs: number; label: string } | null {
  const said = src.trim().replace(/^(?:please\s+)?(?:set|start)\s+(?:an?\s+)?/i, "");
  const later = /^(?:remind me|wake me(?: up)?)\s+(?:to\s+(.+)\s+)?in\s+(.+)$/i.exec(said);
  if (later?.[1]) {
    const secs = parseDuration(later[2]);
    return secs == null ? null : { secs, label: later[1] };
  }
  const named = /^(?:timer|countdown)\s+(?:for\s+|of\s+)?/i;
  const text = (later ? later[2] : said.replace(named, "").replace(/^in\s+/i, "")).replace(/\s+(?:timer|countdown)$/i, "");
  // "timer 10": a number alone is minutes, once you've said it's a timer.
  if (named.test(said) && /^\d+(\.\d+)?$/.test(text)) return parseTimer(`${text}m`);
  const whole = parseDuration(text);
  if (whole != null) return { secs: whole, label: "" };
  if (!/^\d/.test(text)) {
    // "tea 5m", "pasta 8 min": a short label, then the duration.
    const words = text.split(/\s+/);
    for (let n = 1; n < words.length && n <= 4; n++) {
      if (!/^\d/.test(words[n])) continue;
      const secs = parseDuration(words.slice(n).join(" "));
      if (secs != null) return { secs, label: words.slice(0, n).join(" ") };
    }
    return null;
  }
  // The longest leading run of words that is a duration; the rest is the label.
  const words = text.split(/\s+/);
  for (let n = words.length; n > 0; n--) {
    const secs = parseDuration(words.slice(0, n).join(" "));
    if (secs != null) {
      const rest = words.slice(n).join(" ");
      // "1.5 hours in minutes" asks for a conversion.
      if (/^(?:in|to|into)\s+(?:seconds?|minutes?|hours?|days?|weeks?|secs?|mins?|hrs?)$/i.test(rest)) return null;
      const label = rest
        .replace(/^(for|to)\s+/i, "")
        .trim();
      return { secs, label };
    }
  }
  return null;
}

/** How well an emoji fits ":query": whole label, a whole word of it, a tag,
 *  the start of the label, anywhere in it. 0 = no match. */
export function emojiScore(e: { label: string; tags?: string[] }, t: string): number {
  const label = e.label.toLowerCase();
  if (label === t) return 100;
  if (e.tags?.includes(t)) return 80;
  if (label.split(/[\s:-]+/).includes(t)) return 60;
  if (label.startsWith(t)) return 50;
  if (e.tags?.some((x) => x.startsWith(t))) return 30;
  if (label.includes(t)) return 10;
  return 0;
}

/** File endings that are also (rare) domain endings: "notes.md" or
 *  "node.js" is a file name, not a site. */
const FILE_ENDINGS = new Set("js ts jsx tsx mjs cjs py rs go md txt json yml yaml toml lock exe msi dll bat sh ps1 cmd pdf png jpg jpeg gif webp svg mp3 mp4 mov zip rar csv doc docx xls xlsx ppt pptx log ini cfg c h cpp cs java kt rb php tar gz tgz bz2 xz 7z iso dmg deb rpm apk msix appx".split(" "));

/** "github.com", "news.ycombinator.com/item" — a bare site name to open. */
export function looksLikeDomain(text: string): boolean {
  const m = /^[\w-]+(\.[\w-]+)*\.([a-z][a-z0-9-]*[a-z0-9])(\/\S*)?$/i.exec(text);
  if (!m) return false;
  return /^www\./i.test(text) || !!m[3] || !FILE_ENDINGS.has(m[2].toLowerCase());
}
