// Formatting shared by the notch and the main window. Pure functions only.

import { dateText, numberText } from "./intl";

const SYMBOL: Record<string, string> = { INR: "₹", USD: "$", EUR: "€", GBP: "£" };

/** "1 app", "12 apps". */
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** 125000 INR -> "₹1,250"; 1250 USD -> "$12.50". Indian grouping for INR. */
export function money(minor: number, currency: string, opts: { sign?: boolean } = {}): string {
  const sym = SYMBOL[currency] ?? `${currency} `;
  const neg = minor < 0;
  const abs = Math.abs(minor) / 100;
  const whole = Number.isInteger(abs);
  const num = numberText(abs, currency === "INR" ? "en-IN" : "en-US", {
    minimumFractionDigits: whole ? 0 : 2,
    maximumFractionDigits: 2,
  });
  const sign = neg ? "−" : opts.sign ? "+" : "";
  return `${sign}${sym}${num}`;
}

/** Compact money for tight spaces: ₹1.2L, ₹45K, $3.4K. */
export function moneyShort(minor: number, currency: string): string {
  const sym = SYMBOL[currency] ?? `${currency} `;
  const v = Math.abs(minor) / 100;
  const sign = minor < 0 ? "−" : "";
  const value = currency === "INR"
    ? compact(v, [[1, ""], [1e3, "K"], [1e5, "L"], [1e7, "Cr"]])
    : compact(v, [[1, ""], [1e3, "K"], [1e6, "M"]]);
  return `${sign}${sym}${value}`;
}

/** Advance if the same rounding used for display reaches the next unit. */
function compact(n: number, units: readonly (readonly [number, string])[]): string {
  let i = 0;
  while (i < units.length - 1) {
    const scale = units[i][0];
    const next = units[i + 1][0];
    if (!(n >= next || Number(trim(n / scale)) >= next / scale)) break;
    i++;
  }
  const [scale, suffix] = units[i];
  return `${trim(n / scale)}${suffix}`;
}

function trim(n: number): string {
  return n >= 100 ? Math.round(n).toString() : n.toFixed(1).replace(/\.0$/, "");
}

/** 1536 -> "1.5 KB" */
export function bytes(n: number): string {
  if (!Number.isFinite(n)) return "--";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  const rounded = i === 0 ? String(Math.round(n)) : n.toFixed(n >= 100 ? 0 : 1);
  if (Number(rounded) === 1024 && i < units.length - 1) return `1 ${units[i + 1]}`;
  return `${rounded} ${units[i]}`;
}

/** 2_400_000 -> "2.4M"; 15_300 -> "15.3K" */
export function count(n: number): string {
  if (!Number.isFinite(n)) return "--";
  if (n >= 1e4) return compact(n, [[1e3, "K"], [1e6, "M"], [1e9, "B"], [1e12, "T"]]);
  return n.toLocaleString("en-US");
}

/** Seconds -> "6d 18h", "2h 05m", "14m", "40s". */
export function duration(secs: number): string {
  secs = Math.max(0, Math.round(secs));
  if (secs >= 2 * 86_400) return `${Math.floor(secs / 86_400)}d ${Math.floor((secs % 86_400) / 3600)}h`;
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h > 0) return `${h}h ${String(m).padStart(2, "0")}m`;
  if (m > 0) return `${m}m`;
  return `${secs}s`;
}

/** Milliseconds -> "24:59" or "1:02:03" for a running clock. */
export function clock(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return `${h > 0 ? `${h}:` : ""}${mm}:${String(s).padStart(2, "0")}`;
}

export function stopwatch(ms: number): string {
  const remainder = ms % 1000;
  return `${clock(ms - remainder)}.${Math.floor(remainder / 100)}`;
}

/** Minutes -> "45m", "2h", "1h 30m". */
export function hoursMinutes(mins: number): string {
  if (mins < 60) return `${mins}m`;
  return mins % 60 ? `${Math.floor(mins / 60)}h ${mins % 60}m` : `${mins / 60}h`;
}

/** "in 12m", "in 3h", "now", "5m ago", "yesterday", "3 Dec" */
export function relative(whenMs: number, nowMs = Date.now()): string {
  const d = whenMs - nowMs;
  const a = Math.abs(d);
  const min = 60_000;
  if (a < min) return "now";
  // Under a day: hours and minutes, so 90 minutes reads "1h 30m", not "2h".
  const mins = Math.round(a / min);
  const unit = a < 24 * 60 * min ? hoursMinutes(mins) : null;
  if (unit) return d > 0 ? `in ${unit}` : `${unit} ago`;
  const day = startOfDay(whenMs);
  const today = startOfDay(nowMs);
  const diffDays = Math.round((day - today) / 86_400_000);
  if (diffDays === -1) return "yesterday";
  if (diffDays === 1) return "tomorrow";
  return dayMonth(whenMs, nowMs);
}

export function startOfDay(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

const DATE_LOCALE = "en-GB";

function toDate(d: number | Date): Date {
  return d instanceof Date ? d : new Date(d);
}

/** "Tue" */
export function weekdayShort(d: number | Date): string {
  return dateText(toDate(d), DATE_LOCALE, { weekday: "short" });
}

/** "Tuesday" */
export function weekdayLong(d: number | Date): string {
  return dateText(toDate(d), DATE_LOCALE, { weekday: "long" });
}

/** "T" */
export function weekdayNarrow(d: number | Date): string {
  return dateText(toDate(d), DATE_LOCALE, { weekday: "narrow" });
}

/** "3 Dec", or "3 Dec 2025" when `withYear` is true. */
export function dayMonthShort(d: number | Date, withYear = false): string {
  return dateText(toDate(d), DATE_LOCALE, { day: "numeric", month: "short", ...(withYear ? { year: "numeric" } : {}) });
}

/** "Tue, 3 Dec" */
export function dayShort(d: number | Date): string {
  return dateText(toDate(d), DATE_LOCALE, { weekday: "short", day: "numeric", month: "short" });
}

/** "Tuesday, 3 December" (or "Tuesday, 3 Dec" when `month` is "short"). */
export function dayLong(d: number | Date, month: "short" | "long" = "long"): string {
  return dateText(toDate(d), DATE_LOCALE, { weekday: "long", day: "numeric", month });
}

/** "December 2026" */
export function monthYear(d: number | Date): string {
  return dateText(toDate(d), DATE_LOCALE, { month: "long", year: "numeric" });
}

/** "3 Dec", or "3 Dec 2025" when not this year. */
export function dayMonth(ms: number, nowMs = Date.now()): string {
  const d = new Date(ms);
  const sameYear = d.getFullYear() === new Date(nowMs).getFullYear();
  return dayMonthShort(d, !sameYear);
}

/** Clock time in the OS locale, e.g. "14:05" or "2:05 pm". */
export function time(ms: number): string {
  return dateText(new Date(ms), undefined, { hour: "numeric", minute: "2-digit" });
}

/** Mail list date: time if today, "Tue" within a week, else "3 Dec". */
export function mailDate(ms: number, nowMs = Date.now()): string {
  // Yesterday too: the lists put it under its own heading.
  const yesterday = new Date(nowMs);
  yesterday.setDate(yesterday.getDate() - 1);
  if ([nowMs, yesterday.getTime()].map(startOfDay).includes(startOfDay(ms))) return time(ms);
  const age = nowMs - ms;
  if (age >= 0 && age < 6 * 86_400_000) return weekdayShort(ms);
  return dayMonth(ms, nowMs);
}

/** Local YYYY-MM-DD (matches the Rust side's chrono::Local days). */
export function isoDay(ms = Date.now()): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function pct(n: number): string {
  if (!Number.isFinite(n)) return "--";
  return `${Math.round(n)}%`;
}

/** "Anthropic <billing@anthropic.com>" display: prefer the name. */
export function initials(name: string): string {
  // Drop any email address first: it is not a name. If nothing else is left, use its first letter.
  const withoutEmail = name.replace(/<[^>]*>/g, " ").replace(/\S*@\S*/g, " ");
  const parts = withoutEmail.replace(/[^\p{L}\p{N} ]/gu, " ").trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) {
    const first = name.trim().match(/[\p{L}\p{N}]/u);
    return first ? first[0].toUpperCase() : "?";
  }
  // By code point: some letters take two units, and half of one is no letter.
  const first = (part: string) => [...part][0];
  return (first(parts[0]) + (parts.length > 1 ? first(parts[parts.length - 1]) : "")).toUpperCase();
}

/** Hour of a place's local wall-clock time with no zone ("2026-12-03T14:00"),
 *  in the OS hour style: "2 PM" on a 12-hour clock, "14" on a 24-hour one.
 *  Built and formatted in UTC, so neither the zone offset nor a daylight-saving
 *  gap in the PC's own zone can shift the hour. */
export function hourLabel(localIso: string, locale?: string): string {
  const [y, mo, d, h, mi] = localIso.split(/[-T:]/).map(Number);
  return dateText(new Date(Date.UTC(y, mo - 1, d, h, mi)), locale, { hour: "numeric", timeZone: "UTC" });
}

export function tempC(c: number, unit: "C" | "F"): string {
  return unit === "F" ? `${Math.round((c * 9) / 5 + 32)}°` : `${Math.round(c)}°`;
}

/** Wind from km/h: "16 km/h" in C, "10 mph" in F. */
export function windSpeed(kmh: number, unit: "C" | "F"): string {
  return unit === "F" ? `${Math.round(kmh * 0.621371)} mph` : `${Math.round(kmh)} km/h`;
}

/** Words and characters for the clipboard meta line. Word segmentation
 *  (not just whitespace) so scripts written without spaces — Chinese,
 *  Japanese, Thai — count as more than one word. */
export function textMeta(t: string): { words: number; chars: number } {
  const chars = [...t].length;
  if (!t.trim()) return { words: 0, chars };
  // Intl.Segmenter is ES2022; the tsconfig lib is ES2020, so type it narrowly.
  type SegmenterCtor = new (locale: undefined, opts: { granularity: "word" }) => {
    segment(input: string): Iterable<{ isWordLike?: boolean }>;
  };
  const Segmenter = (Intl as { Segmenter?: SegmenterCtor }).Segmenter;
  if (typeof Segmenter === "function") {
    let words = 0;
    for (const part of new Segmenter(undefined, { granularity: "word" }).segment(t)) {
      if (part.isWordLike) words++;
    }
    return { words, chars };
  }
  return { words: t.trim().split(/\s+/).length, chars };
}

export function isUrl(t: string): boolean {
  return /^https?:\/\/\S+$/i.test(t.trim());
}

/** Local midnight `n` calendar days after the day holding `ms`. Days are
 *  counted on the calendar, not as 24-hour blocks, so a daylight-saving
 *  change (a 23- or 25-hour day) can't push the result off midnight. */
export function addDays(ms: number, n: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n).getTime();
}

/** Local midnight on the Monday of the week holding `ms`. */
export function mondayOf(ms: number): number {
  const d = new Date(ms);
  return addDays(ms, -((d.getDay() + 6) % 7));
}

/** The 7 local midnights of the week starting at `monday`, plus the
 *  following Monday as the exclusive end. A week is always 7 calendar
 *  dates, even when it lasts 167 or 169 hours. */
export function weekDays(monday: number): { days: number[]; end: number } {
  return { days: Array.from({ length: 7 }, (_, i) => addDays(monday, i)), end: addDays(monday, 7) };
}

/** Hours since local midnight on the wall clock (9:30 -> 9.5), so the
 *  calendar grid lines up on days that skip or repeat an hour. */
export function wallHours(ms: number, dayStart: number): number {
  if (ms <= dayStart) return 0;
  if (ms >= addDays(dayStart, 1)) return 24;
  const d = new Date(ms);
  return d.getHours() + d.getMinutes() / 60 + d.getSeconds() / 3600;
}
