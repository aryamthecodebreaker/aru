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
  return Math.max(1, 300 - gaps * 5);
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
  const text = src.trim().toLowerCase();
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

/** "timer 10m tea", "10m tea", "25m" -> a timer; null if it isn't one. */
export function parseTimer(src: string): { secs: number; label: string } | null {
  const text = src.trim().replace(/^(timer|countdown|remind me in|in)\s+/i, "");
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
      const label = words
        .slice(n)
        .join(" ")
        .replace(/^(for|to)\s+/i, "")
        .trim();
      return { secs, label };
    }
  }
  return null;
}
