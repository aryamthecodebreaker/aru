// Dates and numbers as text, word for word what `toLocaleString` gives.
//
// `toLocaleString` with options makes a new formatter on every call, which
// takes about 100 times as long as using one, and a list asks for one or two
// per row. So each formatter is kept and used again. All are dropped after a
// minute, and at once when the PC's offset from UTC changes, so a laptop that
// travels still shows the right time without a restart.

const KEEP_MS = 60_000;
/** The app uses about 20 kinds, and a few per time zone. */
const MOST = 500;
const dates = new Map<string, Intl.DateTimeFormat>();
const numbers = new Map<string, Intl.NumberFormat>();
let since = 0;
let offset = 0;

function dropOld(): void {
  const now = Date.now();
  const off = new Date(now).getTimezoneOffset();
  // `now < since`: the PC's clock was set back.
  if (off === offset && now >= since && now - since < KEEP_MS && dates.size + numbers.size < MOST) return;
  dates.clear();
  numbers.clear();
  since = now;
  offset = off;
}

/** A kept `new Intl.DateTimeFormat(locale, options)`. Use it straight away; don't store it. */
export function dateFormat(locale: string | undefined, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  dropOld();
  const key = `${locale} ${JSON.stringify(options)}`;
  let f = dates.get(key);
  if (!f) dates.set(key, (f = new Intl.DateTimeFormat(locale, options)));
  return f;
}

/** `d.toLocaleString(locale, options)`. Name the parts wanted: with none, the browser's own defaults differ between date and time. */
export function dateText(d: Date, locale: string | undefined, options: Intl.DateTimeFormatOptions): string {
  // A formatter throws on these; toLocaleString doesn't.
  if (Number.isNaN(d.getTime())) return "Invalid Date";
  return dateFormat(locale, options).format(d);
}

/** `n.toLocaleString(locale, options)`. */
export function numberText(n: number, locale: string, options: Intl.NumberFormatOptions): string {
  dropOld();
  const key = `${locale} ${JSON.stringify(options)}`;
  let f = numbers.get(key);
  if (!f) numbers.set(key, (f = new Intl.NumberFormat(locale, options)));
  return f.format(n);
}
