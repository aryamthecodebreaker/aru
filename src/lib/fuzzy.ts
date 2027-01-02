// Ranking for the command bar. Higher is better; null means no match.
//
// Order of preference: the whole text, then a prefix of the text, then a
// prefix of one of its words ("code" in "Visual Studio Code"), then the
// initials ("vsc"), then letters of its words in order ("vscd"), then one
// typo ("calender").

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
  if (q.length < 2) return null;
  const skipped = lettersOf(q, words);
  if (skipped != null) return Math.max(TYPO + 1, GUESS - skipped * 5);
  return words.some((w) => oneTypo(q, w)) ? TYPO : null;
}

/** The most a guess can score: letters picked out of words, or a typo. */
const GUESS = 300;
const TYPO = 100;

/** Letters skipped when `q` is spelled from the words in order, each letter
 *  starting a word or following on in the same one: "vscd" in "visual studio
 *  code", but not "wifi" in "what's using this file". Null if it can't be.
 *
 *  Works from the last word back, keeping the fewest skipped for each place in
 *  `q`, so a long snippet costs its length and not every way to spell `q`. */
function lettersOf(q: string, words: string[]): number | null {
  // Words hold only letters and digits. Nobody spells out this many either.
  if (q.length > 64 || /[^a-z0-9]/.test(q)) return null;
  const none = Infinity;
  // later[i]: the fewest skipped to spell q from its letter i, in the words
  // after this one.
  let later: number[] = Array(q.length + 1).fill(none);
  later[q.length] = 0;
  for (let w = words.length - 1; w >= 0; w--) {
    const word = words[w];
    const here = later.map((n) => n + 1);
    here[q.length] = 0;
    for (let i = 0; i < q.length; i++) {
      if (word[0] !== q[i]) continue;
      // Take one letter of this word, then two, and so on.
      let from = 0;
      let lost = 0;
      for (let n = i; n < q.length; n++) {
        const at = word.indexOf(q[n], from);
        if (at < 0) break;
        lost += at - from;
        from = at + 1;
        here[i] = Math.min(here[i], lost + later[n + 1]);
      }
    }
    later = here;
  }
  return later[0] === none ? null : later[0];
}

/** One wrong, missing, extra or swapped letter in a word of five or more. The
 *  first letter has to be right, so "house" doesn't find "mouse". */
function oneTypo(q: string, word: string): boolean {
  if (q.length < 5 || word.length < 5 || q[0] !== word[0] || Math.abs(q.length - word.length) > 1) return false;
  let i = 0;
  while (i < q.length && q[i] === word[i]) i++;
  const [a, b] = [q.slice(i), word.slice(i)];
  return a.slice(1) === b.slice(1) || a.slice(1) === b || a === b.slice(1) || (a[0] === b[1] && a[1] === b[0] && a.slice(2) === b.slice(2));
}

/** Guesses go when anything in the list really matches. Items with no `match`
 *  (answers, the web) always stay. */
export function dropGuesses<T extends { match?: number }>(items: T[]): T[] {
  const real = (it: T) => it.match != null && it.match > GUESS;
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

/** Like fuzzyAny, and several typed words may come in any order from any of
 *  the texts ("files rename"), below a phrase match and above a guess. */
export function fuzzyWords(query: string, texts: string[]): number | null {
  const direct = fuzzyAny(query, texts);
  if (direct != null && direct >= 450) return direct;
  const tokens = norm(query).split(/\s+/).filter(Boolean);
  if (tokens.length > 1 && tokens.length <= 8 && tokens.every((t) => t.length >= 2)) {
    const words = norm(texts.join(" ")).split(/[^a-z0-9]+/);
    if (tokens.every((t) => words.some((w) => w.startsWith(t)))) return 420;
  }
  return direct;
}

/** What "open my mail" or "calendar panel" is after: "mail", "calendar".
 *  The text itself when nothing else would be left. */
export function askedFor(text: string): string {
  const name = text
    .trim()
    .replace(/^(?:open|show(?: me)?|launch|start|run|go to|switch to|turn on)\s+(?:(?:the|my)\s+)?/i, "")
    .replace(/\s+(?:panel|page|app|window)$/i, "");
  return name || text.trim();
}

/** "25m", "1h 30m", "90s", "10 min", "1.5h" -> seconds. Null for anything
 *  else, and for zero or more than a day. */
export function parseDuration(src: string): number | null {
  const secs = durationSeconds(src);
  return secs != null && secs > 0 && secs <= 86_400 ? secs : null;
}

function durationSeconds(src: string): number | null {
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
  return Math.round(total);
}

/** Parses reminders such as "remind me at 5pm", "remind me tomorrow at 9am",
 *  and "alarm 6:45" into a local clock timestamp. */
export function parseClock(
  src: string,
  now = Date.now(),
): { at: number; label: string } | null {
  let text = src.trim().replace(/\s+/g, " ").replace(/^please\s+/i, "");

  const prefix = /^(remind me|wake me(?: up)?|alarm)\s+(.+)$/i.exec(text);
  const implicitDay = /^(today|tomorrow)\b/i.test(text);
  if (!prefix && !implicitDay) return null;

  const isAlarm = prefix?.[1].toLowerCase() === "alarm";
  const weekday = [
    "mon(?:day)?",
    "tue(?:sday)?",
    "wed(?:nesday)?",
    "thu(?:rsday)?",
    "fri(?:day)?",
    "sat(?:urday)?",
    "sun(?:day)?",
  ].join("|");
  const month = [
    "jan(?:uary)?",
    "feb(?:ruary)?",
    "mar(?:ch)?",
    "apr(?:il)?",
    "may",
    "jun(?:e)?",
    "jul(?:y)?",
    "aug(?:ust)?",
    "sep(?:tember)?",
    "oct(?:ober)?",
    "nov(?:ember)?",
    "dec(?:ember)?",
  ].join("|");
  const dayOfMonth = String.raw`\d{1,2}(?:st|nd|rd|th)?`;
  const unsupportedDate = new RegExp(
    `(?:^|\\s)(?:on\\s+(?:the\\s+)?${dayOfMonth}(?:\\s+(?:of\\s+)?(?:${month}))?|on\\s+(?:${month})\\s+${dayOfMonth}|on\\s+(?:${weekday})|next\\s+(?:${weekday}|week)|in\\s+\\d+\\s+days?|every\\s+(?:day|week|weekday)|day\\s+after\\s+tomorrow|(?:${weekday}))\\s*$`,
    "i",
  );

  const clockPattern = String.raw`(noon|midnight|\d{1,2}(?::\d{2})?\s*[ap]\.?m\.?|\d{1,2}:\d{2})`;
  let rawTime: string;
  let day: string | undefined;
  let label = "";

  if (isAlarm) {
    const match = new RegExp(`^${clockPattern}$`, "i").exec(prefix[2]);
    if (!match) return null;
    rawTime = match[1];
  } else if (prefix) {
    const match = new RegExp(
      `^(?:(today|tomorrow)\\s+)?(?:(?:to\\s+)?(.+?)\\s+)?at\\s+${clockPattern}(?:\\s+(today|tomorrow))?(?:\\s+to\\s+(.+))?$`,
      "i",
    ).exec(prefix[2]);
    if (!match) return null;
    day = match[1]?.toLowerCase() ?? match[4]?.toLowerCase();
    if (match[1] && match[4]) return null;
    const labelBeforeClock = match[2]?.replace(/^to\s+/i, "").trim() ?? "";
    if (unsupportedDate.test(labelBeforeClock)) return null;
    const trailingDay = /\s+(today|tomorrow)$/i.exec(labelBeforeClock);
    if (trailingDay) {
      if (day) return null;
      day = trailingDay[1].toLowerCase();
    }
    label = [
      (trailingDay ? labelBeforeClock.slice(0, trailingDay.index) : labelBeforeClock).trim(),
      match[5],
    ]
      .filter(Boolean)
      .join(" ");
    rawTime = match[3];
  } else {
    const match = new RegExp(
      `^(today|tomorrow)\\s+at\\s+${clockPattern}(?:\\s+to\\s+(.+))?$`,
      "i",
    ).exec(text);
    if (!match) return null;
    day = match[1].toLowerCase();
    rawTime = match[2];
    label = match[3] ?? "";
  }

  rawTime = rawTime.toLowerCase().replace(/\s+/g, "");
  let hour: number;
  let minute = 0;

  if (rawTime === "noon") {
    hour = 12;
  } else if (rawTime === "midnight") {
    hour = 0;
  } else {
    const match = /^(\d{1,2})(?::(\d{2}))?([ap]\.?m\.?)?$/i.exec(rawTime);
    if (!match) return null;

    hour = Number(match[1]);
    minute = Number(match[2] ?? 0);
    const meridiem = match[3];

    if (minute > 59) return null;

    if (meridiem) {
      if (hour < 1 || hour > 12) return null;
      hour %= 12;
      if (meridiem.startsWith("p")) hour += 12;
    } else if (match[2] == null || hour > 23) {
      return null;
    }
  }

  if (minute > 59) return null;

  const clockTimesOn = (date: Date): Date[] => {
    const target = new Date(date);
    target.setHours(hour, minute, 0, 0);

    // During fall-back, setHours chooses the earlier of two matching local times.
    const offsetChange =
      new Date(target.getTime() + 36 * 60 * 60 * 1000).getTimezoneOffset() -
      target.getTimezoneOffset();
    if (offsetChange > 0) {
      const repeated = new Date(target.getTime() + offsetChange * 60 * 1000);
      if (
        repeated.getFullYear() === target.getFullYear() &&
        repeated.getMonth() === target.getMonth() &&
        repeated.getDate() === target.getDate() &&
        repeated.getHours() === hour &&
        repeated.getMinutes() === minute
      ) {
        return [target, repeated];
      }
    }

    return [target];
  };

  const targetDate = new Date(now);
  if (day === "tomorrow") targetDate.setDate(targetDate.getDate() + 1);

  let target =
    day === "tomorrow"
      ? clockTimesOn(targetDate)[0]
      : clockTimesOn(targetDate).find((candidate) => candidate.getTime() > now);

  if (day === "today" && !target) return null;

  // Without an explicit day, a past clock time means the next occurrence.
  if (!target) {
    targetDate.setDate(targetDate.getDate() + 1);
    target = clockTimesOn(targetDate)[0];
  }

  return { at: target.getTime(), label };
}

/** "timer 10m tea", "10m tea", "25m", "set a timer for 5 minutes",
 *  "remind me to stretch in half an hour", or a clock-time reminder. */
export function parseTimer(
  src: string,
  now = Date.now(),
): { secs: number; label: string; at?: number } | null {
  const clock = parseClock(src, now);
  if (clock) {
    return {
      secs: Math.ceil((clock.at - now) / 1000),
      label: clock.label,
      at: clock.at,
    };
  }

  const said = src.trim().replace(/^(?:please\s+)?(?:set|start)\s+(?:an?\s+)?/i, "");
  const later = /^(?:remind me|wake me(?: up)?)\s+(?:to\s+(.+)\s+)?in\s+(.+)$/i.exec(said);
  if (later?.[1]) {
    const secs = parseDuration(later[2]);
    return secs == null ? null : { secs, label: later[1] };
  }
  const named = /^(?:timer|countdown)\s+(?:for\s+|of\s+)?/i;
  const text = (later ? later[2] : said.replace(named, "").replace(/^in\s+/i, "")).replace(/\s+(?:timer|countdown)$/i, "");
  // "timer 10": a number alone is minutes, once you've said it's a timer.
  if (named.test(said) && /^\d+(\.\d+)?$/.test(text)) return parseTimer(`${text}m`, now);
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
    const secs = durationSeconds(words.slice(0, n).join(" "));
    // An out-of-range duration is not a shorter timer with a numeric label.
    if (secs != null && (secs <= 0 || secs > 86_400)) return null;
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

/** File endings that are also (rare) domain endings: "notes.md" or
 *  "node.js" is a file name, not a site. */
const FILE_ENDINGS = new Set("js ts jsx tsx mjs cjs py rs go md txt json yml yaml toml lock exe msi dll bat sh ps1 cmd pdf png jpg jpeg gif webp svg mp3 mp4 mov zip rar csv doc docx xls xlsx ppt pptx log ini cfg c h cpp cs java kt rb php tar gz tgz bz2 xz 7z iso dmg deb rpm apk msix appx".split(" "));

/** "github.com", "news.ycombinator.com/item" — a bare site name to open. */
export function looksLikeDomain(text: string): boolean {
  const m = /^[\w-]+(\.[\w-]+)*\.([a-z][a-z0-9-]*[a-z0-9])(\/\S*)?$/i.exec(text);
  if (!m) return false;
  return /^www\./i.test(text) || !!m[3] || !FILE_ENDINGS.has(m[2].toLowerCase());
}
