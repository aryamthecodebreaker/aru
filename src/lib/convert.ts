// Conversions for the command bar: units ("5 km to mi", "72f"), currencies
// ("100 usd to inr", "$20", using saved ECB rates) and time zones
// ("time in tokyo", "5pm london in ist"). Pure functions, no network.

import { dateFormat, dateText, numberText } from "./intl";
import { countryZone } from "./worldclock";

export type Converted = {
  /** The answer, ready to show: "3.11 mi". */
  title: string;
  /** What was asked: "5 km =". */
  sub: string;
  /** What Copy puts on the clipboard: "3.11". */
  copy: string;
};

/** A list to look typed words up in. A plain object also answers to
 *  "constructor", which someone can type. */
const words = <T>(o: Record<string, T>): Record<string, T> => Object.assign(Object.create(null) as Record<string, T>, o);

// ------------------------------------------------------------------ numbers

/** Sensible digits: 3.10686 -> "3.11", 0.000123 -> "0.000123", 12500 -> "12,500". */
export function nice(v: number): string {
  if (!Number.isFinite(v)) return "";
  const a = Math.abs(v);
  // Two decimals from 1 up; below 1, three significant digits.
  const digits = a === 0 || a >= 1 ? 2 : 2 - Math.floor(Math.log10(a));
  // Too small to write out: 1.25e-13, not 0.
  if (digits > 8) return Number(v.toPrecision(3)).toExponential();
  const r = Number(v.toFixed(digits));
  return numberText(r, "en-US", { maximumFractionDigits: 8 });
}

const NUM = String.raw`[-+]?(?:\d{1,3}(?:,\d{3})+|\d+)?(?:\.\d+)?(?:e[-+]?\d+)?`;
const SEP = String.raw`\s+(?:to|in|into|as|=)\s+|\s*(?:->|→|=)\s*`;
// `m` is not here: it is also metres / m/s / m², and is only read as
// "million" when a currency follows (see the fallback in parseConvert).
const MULT = String.raw`k|mn|bn|lakhs?|lac|crores?|cr|million|billion`;

/** "1.5k", "2 lakh" -> 1500, 200000 */
function amountOf(num: string, mult?: string): number | null {
  if (!num || num === "." || /^[-+]$/.test(num)) return null;
  let n = Number(num.replace(/,/g, ""));
  if (!Number.isFinite(n)) return null;
  const m = (mult ?? "").toLowerCase();
  if (m === "k") n *= 1e3;
  else if (m === "m" || m === "mn" || m === "million") n *= 1e6;
  else if (m === "b" || m === "bn" || m === "billion") n *= 1e9;
  else if (m === "lakh" || m === "lakhs" || m === "lac") n *= 1e5;
  else if (m === "crore" || m === "crores" || m === "cr") n *= 1e7;
  else if (m) return null;
  return Number.isFinite(n) ? n : null;
}

// -------------------------------------------------------------------- units

type Unit = { dim: string; f: number; label: string; names: string[] };

const U = (dim: string, f: number, label: string, ...names: string[]): Unit => ({ dim, f, label, names: [label, ...names] });

const UNITS: Unit[] = [
  // length, metres
  U("len", 0.001, "mm", "millimeter", "millimeters", "millimetre", "millimetres"),
  U("len", 0.01, "cm", "centimeter", "centimeters", "centimetre", "centimetres"),
  U("len", 1, "m", "meter", "meters", "metre", "metres"),
  U("len", 1000, "km", "kms", "kilometer", "kilometers", "kilometre", "kilometres"),
  U("len", 0.0254, "in", "inch", "inches", '"'),
  U("len", 0.3048, "ft", "feet", "foot", "'"),
  U("len", 0.9144, "yd", "yard", "yards"),
  U("len", 1609.344, "mi", "mile", "miles"),
  U("len", 1852, "nmi", "nautical mile", "nautical miles"),
  // mass, kilograms
  U("mass", 1e-6, "mg", "milligram", "milligrams"),
  U("mass", 0.001, "g", "gram", "grams", "gm", "gms"),
  U("mass", 1, "kg", "kgs", "kilo", "kilos", "kilogram", "kilograms"),
  U("mass", 1000, "t", "tonne", "tonnes", "ton", "tons"),
  U("mass", 0.028349523125, "oz", "ounce", "ounces"),
  U("mass", 0.45359237, "lb", "lbs", "pound", "pounds"),
  U("mass", 6.35029318, "st", "stone", "stones"),
  // volume, litres
  U("vol", 0.001, "ml", "milliliter", "milliliters", "millilitre", "millilitres"),
  U("vol", 1, "l", "liter", "liters", "litre", "litres", "ltr"),
  U("vol", 0.00492892159375, "tsp", "teaspoon", "teaspoons"),
  U("vol", 0.01478676478125, "tbsp", "tablespoon", "tablespoons"),
  U("vol", 0.24, "cup", "cups"),
  U("vol", 0.0295735295625, "fl oz", "floz", "fluid ounce", "fluid ounces"),
  U("vol", 0.473176473, "pt", "pint", "pints"),
  U("vol", 3.785411784, "gal", "gallon", "gallons"),
  // area, square metres
  U("area", 1, "m²", "m2", "sqm", "sq m", "square meter", "square meters", "square metre", "square metres"),
  U("area", 0.09290304, "ft²", "ft2", "sqft", "sq ft", "square foot", "square feet"),
  U("area", 1e6, "km²", "km2", "sq km", "square kilometer", "square kilometers"),
  U("area", 4046.8564224, "acre", "acres"),
  U("area", 10000, "ha", "hectare", "hectares"),
  // speed, metres per second
  U("speed", 1, "m/s", "mps"),
  U("speed", 1 / 3.6, "km/h", "kmh", "kph", "kmph"),
  U("speed", 0.44704, "mph"),
  U("speed", 1852 / 3600, "kn", "knot", "knots"),
  // data, bytes
  U("data", 1 / 8, "bit", "bits"),
  U("data", 1, "B", "byte", "bytes"),
  U("data", 1e3, "KB", "kilobyte", "kilobytes"),
  U("data", 1e6, "MB", "megabyte", "megabytes"),
  U("data", 1e9, "GB", "gigabyte", "gigabytes", "gigs"),
  U("data", 1e12, "TB", "terabyte", "terabytes"),
  U("data", 1024, "KiB"),
  U("data", 1024 ** 2, "MiB"),
  U("data", 1024 ** 3, "GiB"),
  U("data", 1024 ** 4, "TiB"),
  // time, seconds
  U("time", 0.001, "ms", "millisecond", "milliseconds"),
  U("time", 1, "s", "sec", "secs", "second", "seconds"),
  U("time", 60, "min", "mins", "minute", "minutes"),
  U("time", 3600, "h", "hr", "hrs", "hour", "hours"),
  U("time", 86400, "day", "days"),
  U("time", 604800, "week", "weeks", "wk"),
  U("time", 31557600, "year", "years", "yr", "yrs"),
  // energy, joules
  // "Calories" on food are kilocalories; the symbol "cal" is the small one.
  U("energy", 4184, "kcal", "calorie", "calories", "kilocalorie", "kilocalories"),
  U("energy", 4.184, "cal"),
  U("energy", 1000, "kJ", "kilojoule", "kilojoules"),
  U("energy", 3.6e6, "kWh", "kilowatt hour", "kilowatt hours"),
];

/** Temperatures don't scale from zero, so they're handled apart. */
const TEMPS = words<"C" | "F" | "K">({
  c: "C", "°c": "C", celsius: "C", centigrade: "C", degc: "C",
  f: "F", "°f": "F", fahrenheit: "F", degf: "F",
  k: "K", kelvin: "K",
});
const toC = (v: number, u: "C" | "F" | "K") => (u === "C" ? v : u === "F" ? ((v - 32) * 5) / 9 : v - 273.15);
const fromC = (c: number, u: "C" | "F" | "K") => (u === "C" ? c : u === "F" ? (c * 9) / 5 + 32 : c + 273.15);
const TEMP_LABEL = { C: "°C", F: "°F", K: "K" } as const;

const BY_NAME = new Map<string, Unit>();
for (const u of UNITS) for (const n of u.names) BY_NAME.set(n.toLowerCase(), u);
// Data units are case-sensitive in theory, but people type "gb" and "mb".
// Only "b" stays ambiguous (bit or byte), so a bare lowercase "b" is bytes.

function unitOf(s: string): Unit | null {
  const typed = s.trim().replace(/\.$/, "");
  // A big C, "Cal", is how food packets write the kilocalorie.
  return BY_NAME.get(typed === "Cal" ? "kcal" : typed.toLowerCase()) ?? null;
}

/** When nothing follows "to": metric <-> imperial. */
const PAIR: Record<string, string> = {
  mm: "in", cm: "in", m: "ft", km: "mi", in: "cm", ft: "m", yd: "m", mi: "km", nmi: "km",
  mg: "oz", g: "oz", kg: "lb", t: "lb", oz: "g", lb: "kg", st: "kg",
  ml: "fl oz", l: "gal", tsp: "ml", tbsp: "ml", cup: "ml", "fl oz": "ml", pt: "l", gal: "l",
  "m²": "ft²", "ft²": "m²", "km²": "acre", acre: "ha", ha: "acre",
  "km/h": "mph", mph: "km/h", "m/s": "km/h", kn: "km/h",
  KB: "KiB", MB: "MiB", GB: "GiB", TB: "TiB", KiB: "KB", MiB: "MB", GiB: "GB", TiB: "TB", bit: "B", B: "bit",
  kcal: "kJ", cal: "kJ", kJ: "kcal", kWh: "kJ",
};

/** Word labels take an s when the number isn't 1: "14 days", "1 day". Symbols don't. */
const PLURAL: Record<string, string> = { day: "days", week: "weeks", year: "years", cup: "cups", acre: "acres", bit: "bits" };
/** `shown` is the number as written, so "1" after rounding still counts as one. */
const unitWord = (label: string, shown: string): string => (shown !== "1" && shown !== "-1" && PLURAL[label] ? PLURAL[label] : label);

function convertUnits(amount: number, fromS: string, toS: string | null, said?: string): Converted | null {
  const ft = TEMPS[fromS.trim().toLowerCase()];
  if (ft) {
    const tt = toS ? TEMPS[toS.trim().toLowerCase()] : ft === "C" ? "F" : "C";
    if (!tt || tt === ft) return null;
    const v = fromC(toC(amount, ft), tt);
    return { title: `${nice(v)} ${TEMP_LABEL[tt]}`, sub: `${nice(amount)} ${TEMP_LABEL[ft]} =`, copy: nice(v).replace(/,/g, "") };
  }
  const from = unitOf(fromS);
  if (!from) return null;
  let to: Unit | null;
  if (toS) to = unitOf(toS);
  else {
    // A bare "5m" is a timer and "5 min" or "2 hours" are durations, not
    // conversions; only offer a default when the unit is unmistakable.
    if (from.dim === "time" || from.label === "m" || from.label === "t" || from.label === "B" || from.label === "in") return null;
    to = PAIR[from.label] ? unitOf(PAIR[from.label]) : null;
  }
  if (!to || to.dim !== from.dim || to === from) return null;
  const v = (amount * from.f) / to.f;
  if (!Number.isFinite(v)) return null;
  // Nobody is "5.91 feet" tall.
  const inches = Math.round(v * 12);
  const tall = to.label === "ft" && from.dim === "len" && v >= 1 && v < 10 && inches % 12 ? ` (${Math.floor(inches / 12)} ft ${inches % 12} in)` : "";
  const shown = nice(v);
  return { title: `${shown} ${unitWord(to.label, shown)}${tall}`, sub: `${said ?? `${nice(amount)} ${unitWord(from.label, nice(amount))}`} =`, copy: shown.replace(/,/g, "") };
}

// --------------------------------------------------------------- currencies

export type Rates = { base: string; date: string; rates: Record<string, number>; fetched_at: number };

const CUR_WORDS = words<string>({
  $: "USD", us$: "USD", dollar: "USD", dollars: "USD", usd: "USD", bucks: "USD",
  "₹": "INR", rs: "INR", "rs.": "INR", rupee: "INR", rupees: "INR", inr: "INR",
  "€": "EUR", euro: "EUR", euros: "EUR",
  "£": "GBP", pound: "GBP", pounds: "GBP", quid: "GBP", gbp: "GBP",
  "¥": "JPY", yen: "JPY",
  yuan: "CNY", rmb: "CNY",
  a$: "AUD", c$: "CAD", s$: "SGD", hk$: "HKD", nz$: "NZD",
  franc: "CHF", francs: "CHF",
  won: "KRW", "₩": "KRW",
  dirham: "AED", dirhams: "AED",
});

/** Codes the ECB publishes plus a few people ask for; anything else must be in the rates. */
function currencyOf(s: string, rates: Rates | null): string | null {
  const k = s.trim().toLowerCase();
  if (CUR_WORDS[k]) return CUR_WORDS[k];
  if (/^[a-z]{3}$/.test(k)) {
    const code = k.toUpperCase();
    if (!rates || code in rates.rates) return code;
  }
  return null;
}

/** The currency people here think in, from the system's region. */
export function homeCurrency(locale = typeof navigator !== "undefined" ? navigator.language : "en-US"): string {
  const region = (/[-_]([A-Z]{2})\b/i.exec(locale)?.[1] ?? "").toUpperCase();
  const EURO = "AT BE BG CY DE EE ES FI FR GR HR IE IT LT LU LV MT NL PT SI SK".split(" ");
  if (EURO.includes(region)) return "EUR";
  const MAP: Record<string, string> = {
    IN: "INR", US: "USD", GB: "GBP", JP: "JPY", CN: "CNY", AU: "AUD", CA: "CAD", SG: "SGD", HK: "HKD", NZ: "NZD",
    CH: "CHF", KR: "KRW", AE: "AED", SE: "SEK", NO: "NOK", DK: "DKK", PL: "PLN", BR: "BRL", MX: "MXN", ZA: "ZAR",
    TR: "TRY", ID: "IDR", MY: "MYR", TH: "THB", PH: "PHP", IL: "ILS", CZ: "CZK", HU: "HUF", RO: "RON", IS: "ISK",
  };
  return MAP[region] ?? "USD";
}

/** Decimals for an amount: cents, four places below 1, and more for a tiny
 *  one, so it never reads as nothing. */
const moneyDigits = (v: number): number => {
  const a = Math.abs(v);
  return a === 0 || a >= 1 ? 2 : a >= 0.001 ? 4 : Math.min(20, 2 - Math.floor(Math.log10(a)));
};

export function money(v: number, code: string): string {
  try {
    return numberText(v, "en-US", { style: "currency", currency: code, maximumFractionDigits: moneyDigits(v) });
  } catch {
    return `${nice(v)} ${code}`;
  }
}

function convertMoney(amount: number, from: string, to: string, rates: Rates): Converted | null {
  const a = rates.rates[from];
  const b = rates.rates[to];
  if (!a || !b || from === to) return null;
  const v = (amount / a) * b;
  if (!Number.isFinite(v)) return null;
  // Rounded the same way as the title, so what's copied is what's shown.
  const digits = moneyDigits(v);
  const copy = numberText(v, "en-US", { useGrouping: false, minimumFractionDigits: digits, maximumFractionDigits: digits });
  return { title: money(v, to), sub: `${money(amount, from)} =`, copy };
}

// ------------------------------------------------------------------- parser

export type Ask =
  | { kind: "money"; amount: number; from: string; to: string | null }
  /** `said`: how to show an amount given in two units, "5 ft 11 in". */
  | { kind: "units"; amount: number; from: string; to: string | null; said?: string };

/** Units people say in twos, and how many of the small one make the big one. */
const TWOS: Record<string, [small: string, per: number]> = { ft: ["in", 12], lb: ["oz", 16], st: ["lb", 14] };

/** "5 ft 11", "5'11\"", "6 lb 4 oz" */
function twoUnits(left: string): { amount: number; from: string; said: string } | null {
  const m = /^(\d+)\s*([a-z']+)\s*(\d+(?:\.\d+)?)\s*([a-z"]*)$/i.exec(left);
  const big = m && unitOf(m[2]);
  const two = big && TWOS[big.label];
  if (!m || !two || (m[4] && unitOf(m[4])?.label !== two[0]) || Number(m[3]) >= two[1]) return null;
  return { amount: Number(m[1]) + Number(m[3]) / two[1], from: big.label, said: `${m[1]} ${big.label} ${m[3]} ${two[0]}` };
}

const isCurrency = (s: string, rates: Rates | null) => {
  const k = s.trim().toLowerCase();
  return !!CUR_WORDS[k] || (/^[a-z]{3}$/.test(k) && (rates ? k.toUpperCase() in rates.rates : COMMON.has(k)));
};
/** Codes read as money before any rates have loaded; other three-letter words are just words. */
const COMMON = new Set("usd inr eur gbp jpy cny aud cad sgd hkd nzd chf krw aed".split(" "));

/** The many ways people ask, as "<amount> <from> to <to>". */
function plainAsk(src: string, rates: Rates | null): string {
  const text = src.trim().replace(/\s+/g, " ").replace(/\s*\?$/, "").replace(/^(?:what(?:'s| is)|convert)\s+/i, "");
  const many = /^how (?:many|much) (.+?) (?:is |are |are there )?in (?:(?:an?|one) |([\d.,]+) ?)?(.+)$/i.exec(text);
  if (many) return `${many[2] ?? 1} ${many[3]} to ${many[1]}`;
  // "usd to inr", "usd inr"
  const pair = /^(\S+)(?: (?:to|in|into))? (\S+)$/i.exec(text);
  if (pair && isCurrency(pair[1], rates) && isCurrency(pair[2], rates)) return `1 ${pair[1]} to ${pair[2]}`;
  // "150 lbs kg"
  const bare = /^([\d.,]+) ?([a-z°"']+) ([a-z°²]+)$/i.exec(text);
  if (bare && !unitOf(`${bare[2]} ${bare[3]}`)) {
    const [a, b] = [unitOf(bare[2]), unitOf(bare[3])];
    if ((a && b && a.dim === b.dim && a !== b) || (isCurrency(bare[2], rates) && isCurrency(bare[3], rates))) return `${bare[1]} ${bare[2]} to ${bare[3]}`;
  }
  return text;
}

/** Is this "100 usd to inr", "$20", "5 km in miles", "72f"? */
export function parseConvert(src: string, rates: Rates | null = null): Ask | null {
  const text = plainAsk(src, rates);
  if (!text || text.length > 60) return null;
  // Split off "to X" at the last separator: "5 in to cm" is inches.
  const split = new RegExp(String.raw`^(.+)(?:${SEP})(.+)$`, "i").exec(text);
  const left = split ? split[1] : text;
  const right = split ? split[2].trim() : null;

  const two = twoUnits(left);
  if (two) {
    if (right && !unitOf(right)) return null;
    // A height on its own is wanted in centimetres.
    return { kind: "units", ...two, to: right ?? (two.from === "ft" ? "cm" : null) };
  }
  // "$20", "₹1,500", "€5k", "us$ 3"
  const pre = new RegExp(String.raw`^(us\$|a\$|c\$|s\$|hk\$|nz\$|\$|₹|€|£|¥|₩|rs\.?)\s*(${NUM})\s*(k|m|mn|bn|lakhs?|lac|crores?|cr|million|billion)?$`, "i").exec(left);
  // "20 usd", "1.5k inr", "2 lakh rupees", "5 km", "72f", "3 fl oz"
  const post = new RegExp(String.raw`^(${NUM})\s*(?:(${MULT})\b)?\s*([^\d\s].*)$`, "i").exec(left);

  if (pre) {
    const amount = amountOf(pre[2], pre[3]);
    const from = currencyOf(pre[1], rates);
    if (amount == null || !from) return null;
    const to = right ? currencyOf(right, rates) : null;
    if (right && !to) return null;
    return { kind: "money", amount, from, to };
  }
  if (!post) return null;
  const amount = amountOf(post[1], post[2]);
  if (amount == null) return null;
  const unit = post[3];
  const cur = currencyOf(unit, rates);
  // "5 m" is metres, "5 t" tonnes. "pound(s)" is both: a currency on the right means money, otherwise mass.
  const moneyWord = !!cur && !TEMPS[unit.toLowerCase()] && (!unitOf(unit) || (!!right && !unitOf(right) && !!currencyOf(right, rates)));
  if (moneyWord) {
    const to = right ? currencyOf(right, rates) : null;
    if (right && !to) return null;
    return { kind: "money", amount, from: cur, to };
  }
  if (unitOf(unit) || TEMPS[unit.toLowerCase()]) {
    if (right && !unitOf(right) && !TEMPS[right.toLowerCase()]) return null;
    return { kind: "units", amount, from: unit, to: right };
  }
  // "5m usd": `m` is million only when a currency follows it. This runs
  // after metres/speed/area have had their chance, so "5 m/s" and "5 m²" stay units.
  const million = new RegExp(String.raw`^(${NUM})\s*m\s*([^\d\s].*)$`, "i").exec(left);
  if (million) {
    const amount = amountOf(million[1], "m");
    const cur = currencyOf(million[2], rates);
    if (amount != null && cur) {
      const to = right ? currencyOf(right, rates) : null;
      if (!right || to) return { kind: "money", amount, from: cur, to };
    }
  }
  // A multiplier glued to a unit: "5k" alone isn't a conversion.
  return null;
}

/** Every answer worth showing for `src`; empty when it isn't a conversion. */
export function convert(src: string, rates: Rates | null, home = homeCurrency()): Converted[] {
  const ask = parseConvert(src, rates);
  if (!ask) return [];
  if (ask.kind === "units") {
    const c = convertUnits(ask.amount, ask.from, ask.to, ask.said);
    return c ? [c] : [];
  }
  if (!rates) return [];
  if (ask.to) {
    const c = convertMoney(ask.amount, ask.from, ask.to, rates);
    return c ? [c] : [];
  }
  // "$20": into your own currency, and USD/EUR when that's where you are.
  const targets = [home, "USD", "EUR"].filter((t, i, a) => t !== ask.from && a.indexOf(t) === i).slice(0, 2);
  return targets.map((t) => convertMoney(ask.amount, ask.from, t, rates)).filter((c): c is Converted => !!c);
}

// --------------------------------------------------------------- time zones

// Real abbreviations; these are the only typed words shown in capitals.
const ZONE_ABBRS = words<string>({
  ist: "Asia/Kolkata",
  pst: "America/Los_Angeles", pdt: "America/Los_Angeles", pt: "America/Los_Angeles",
  mst: "America/Denver", mdt: "America/Denver", mt: "America/Denver",
  cst: "America/Chicago", cdt: "America/Chicago", ct: "America/Chicago",
  est: "America/New_York", edt: "America/New_York", et: "America/New_York",
  utc: "UTC", gmt: "UTC", z: "UTC",
  bst: "Europe/London", uk: "Europe/London",
  cet: "Europe/Paris", cest: "Europe/Paris", eet: "Europe/Athens",
  jst: "Asia/Tokyo", kst: "Asia/Seoul",
  sgt: "Asia/Singapore", hkt: "Asia/Hong_Kong",
  aest: "Australia/Sydney", aedt: "Australia/Sydney", awst: "Australia/Perth",
  nzst: "Pacific/Auckland", nzdt: "Pacific/Auckland",
  pkt: "Asia/Karachi", npt: "Asia/Kathmandu",
  gst: "Asia/Dubai", uae: "Asia/Dubai", wib: "Asia/Jakarta", brt: "America/Sao_Paulo",
});

const ZONES = words<string>({
  ...ZONE_ABBRS,
  // spelled-out names of regions and countries: shown in title case
  india: "Asia/Kolkata", pacific: "America/Los_Angeles", central: "America/Chicago", eastern: "America/New_York",
  britain: "Europe/London", england: "Europe/London", japan: "Asia/Tokyo", korea: "Asia/Seoul", china: "Asia/Shanghai",
  pakistan: "Asia/Karachi", nepal: "Asia/Kathmandu", brazil: "America/Sao_Paulo",
  germany: "Europe/Berlin", france: "Europe/Paris", spain: "Europe/Madrid", italy: "Europe/Rome", netherlands: "Europe/Amsterdam",
  // cities people say that aren't an IANA city name
  "new york": "America/New_York", ny: "America/New_York", nyc: "America/New_York", boston: "America/New_York", miami: "America/New_York",
  "washington": "America/New_York", dc: "America/New_York", atlanta: "America/New_York",
  "san francisco": "America/Los_Angeles", sf: "America/Los_Angeles", "bay area": "America/Los_Angeles", seattle: "America/Los_Angeles",
  la: "America/Los_Angeles", "los angeles": "America/Los_Angeles", "silicon valley": "America/Los_Angeles", "palo alto": "America/Los_Angeles",
  austin: "America/Chicago", dallas: "America/Chicago", houston: "America/Chicago",
  delhi: "Asia/Kolkata", "new delhi": "Asia/Kolkata", mumbai: "Asia/Kolkata", bombay: "Asia/Kolkata", bangalore: "Asia/Kolkata",
  bengaluru: "Asia/Kolkata", chennai: "Asia/Kolkata", hyderabad: "Asia/Kolkata", pune: "Asia/Kolkata", kolkata: "Asia/Kolkata",
  gurgaon: "Asia/Kolkata", gurugram: "Asia/Kolkata", noida: "Asia/Kolkata", jaipur: "Asia/Kolkata", ahmedabad: "Asia/Kolkata",
  beijing: "Asia/Shanghai", shenzhen: "Asia/Shanghai", "hong kong": "Asia/Hong_Kong", "sao paulo": "America/Sao_Paulo",
  "abu dhabi": "Asia/Dubai", "tel aviv": "Asia/Jerusalem", munich: "Europe/Berlin", zurich: "Europe/Zurich",
  "mexico city": "America/Mexico_City", "buenos aires": "America/Argentina/Buenos_Aires", "cape town": "Africa/Johannesburg",
  "kuala lumpur": "Asia/Kuala_Lumpur", "ho chi minh": "Asia/Ho_Chi_Minh", saigon: "Asia/Ho_Chi_Minh", melbourne: "Australia/Melbourne",
  kathmandu: "Asia/Kathmandu", hanoi: "Asia/Ho_Chi_Minh", hawaii: "Pacific/Honolulu", honolulu: "Pacific/Honolulu",
  "local": "local", here: "local", me: "local",
});

let IANA: Map<string, string> | null = null;
function ianaCities(): Map<string, string> {
  if (IANA) return IANA;
  IANA = new Map();
  try {
    const all = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.("timeZone") ?? [];
    for (const z of all) {
      const city = z.split("/").pop()!.replace(/_/g, " ").toLowerCase();
      if (!IANA.has(city)) IANA.set(city, z);
    }
  } catch {
    /* old engine: abbreviations and the list above still work */
  }
  return IANA;
}

/** "tokyo" -> "Asia/Tokyo", "ist" -> "Asia/Kolkata", "local" -> "local". */
export function zoneOf(s: string): string | null {
  // "são paulo" -> "sao paulo": ZONES and the city list are plain ASCII.
  const k = s.trim().normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/\s+time$/, "").replace(/[.,]$/, "");
  if (!k) return null;
  if (ZONES[k]) return ZONES[k];
  const country = countryZone(k);
  if (country) return country;
  const city = ianaCities().get(k);
  if (city) return city;
  // "Asia/Tokyo" typed in full
  if (/^[a-z]+\/[a-z_]+/i.test(s.trim())) {
    try {
      new Intl.DateTimeFormat("en-US", { timeZone: s.trim() });
      return s.trim();
    } catch {
      return null;
    }
  }
  return null;
}

const tz = (z: string) => (z === "local" ? undefined : z);

/** Minutes the zone is ahead of UTC at instant `ms`. */
export function offsetMin(zone: string, ms: number): number {
  if (zone === "local") return -new Date(ms).getTimezoneOffset();
  const p = Object.fromEntries(
    dateFormat("en-US", { timeZone: zone, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric" })
      .formatToParts(new Date(ms))
      .map((x) => [x.type, x.value]),
  );
  const asUtc = Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour % 24, +p.minute);
  return Math.round((asUtc - Math.floor(ms / 60_000) * 60_000) / 60_000);
}

/** The instant when the wall clock in `zone` shows h:m on the same calendar day it is there at `now`. */
export function wallTime(zone: string, h: number, m: number, now: number): number {
  const off = offsetMin(zone, now);
  const there = new Date(now + off * 60_000);
  let guess = Date.UTC(there.getUTCFullYear(), there.getUTCMonth(), there.getUTCDate(), h, m) - off * 60_000;
  // Once more in case a DST change sits between now and then.
  const off2 = offsetMin(zone, guess);
  if (off2 !== off) guess += (off - off2) * 60_000;
  return guess;
}

function clock(ms: number, zone: string): string {
  return dateText(new Date(ms), undefined, { hour: "numeric", minute: "2-digit", timeZone: tz(zone) });
}
function dayKey(ms: number, zone: string): string {
  return new Date(ms).toLocaleDateString("en-CA", { timeZone: tz(zone) });
}
/** "Asia/Kolkata" -> "Kolkata", "local" -> "here". */
function placeName(zone: string, typed: string): string {
  if (zone === "local") return "here";
  const t = typed.trim();
  if (ZONE_ABBRS[t.toLowerCase()]) return t.toUpperCase();
  if (/^(us|usa|uk|uae|nz|hk|ksa|prc|ny|nyc|dc|sf|la)$/i.test(t)) return t.toUpperCase();
  // Uppercase after spaces and punctuation, not after diacritics inside a word.
  if (ZONES[t.toLowerCase()] || countryZone(t) || ianaCities().has(t.toLowerCase())) return t.replace(/(^|[^\p{L}\p{N}])(\p{L})/gu, (_, before, letter) => before + letter.toUpperCase());
  return zone.split("/").pop()!.replace(/_/g, " ");
}
function dayNote(ms: number, from: string, to: string): string {
  const a = dayKey(ms, from);
  const b = dayKey(ms, to);
  if (a === b) return "";
  return b > a ? " (next day)" : " (day before)";
}

/** "5pm", "5:30 pm", "17:30", "noon", "midnight" -> [h, m] */
export function parseClock(s: string): [number, number] | null {
  const t = s.trim().toLowerCase();
  if (t === "noon" || t === "midday") return [12, 0];
  if (t === "midnight") return [0, 0];
  const m = /^(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm|a\.m\.|p\.m\.)?$/.exec(t);
  if (!m) return null;
  let h = Number(m[1]);
  const min = Number(m[2] ?? 0);
  const ap = m[3]?.[0];
  if (!ap && m[2] == null) return null; // "5" alone isn't a time
  if (min > 59) return null;
  if (ap) {
    if (h < 1 || h > 12) return null;
    if (ap === "p" && h !== 12) h += 12;
    if (ap === "a" && h === 12) h = 0;
  } else if (h > 23) return null;
  return [h, min];
}

/** "time in tokyo", "tokyo time", "5pm london in ist", "17:30 ist to pst", "9am in sf". */
export function zoneAnswer(src: string, now = Date.now()): Converted | null {
  const text = src.trim().replace(/\s+/g, " ");
  if (!text || text.length > 60) return null;
  // Current time somewhere.
  const nowIn = /^(?:(?:what(?:'s| is) the )?time (?:in|at) (.+)|(.+?) time|time (.+))$/i.exec(text);
  if (nowIn) {
    const typed = nowIn[1] ?? nowIn[2] ?? nowIn[3];
    const z = zoneOf(typed);
    if (z && z !== "local") {
      const diff = offsetMin(z, now) - offsetMin("local", now);
      const ahead = diff === 0 ? "same as here" : `${fmtDiff(Math.abs(diff))} ${diff > 0 ? "ahead" : "behind"}`;
      return { title: `${clock(now, z)}${dayNote(now, "local", z)}`, sub: `In ${placeName(z, typed)}, ${ahead}`, copy: clock(now, z) };
    }
  }
  // The time now, from one place to another: "india to usa", "now ist to pst".
  const pair = /^(?:now\s+|time\s+)?(\p{L}[\p{L}\p{M} .]*?)\s+(?:time\s+)?(?:to|in|into|vs|->|→)\s+(\p{L}[\p{L}\p{M} .]*?)(?:\s+time)?$/iu.exec(text);
  if (pair) {
    const a = zoneOf(pair[1]);
    const b = zoneOf(pair[2]);
    if (a && b && a !== b) {
      const diff = offsetMin(b, now) - offsetMin(a, now);
      const ahead = diff === 0 ? "same time" : `${fmtDiff(Math.abs(diff))} ${diff > 0 ? "ahead" : "behind"}`;
      const aName = placeName(a, pair[1]);
      const bName = placeName(b, pair[2]);
      return {
        title: `${clock(now, b)}${b === "local" ? "" : ` ${bName}`}${dayNote(now, a, b)}`,
        sub: `${clock(now, a)} ${aName} now = (${ahead})`,
        copy: clock(now, b),
      };
    }
  }
  // A time somewhere, turned into another zone (default: here).
  const m = /^(\d{1,2}(?:[:.]\d{2})?(?:\s*[ap]\.?m\.?)?|noon|midnight)\s+(?:in\s+)?(\p{L}[\p{L}\p{M}/_ .]*?)?(?:\s+time)?(?:\s+(?:to|in|into|=|->|→)\s+(\p{L}[\p{L}\p{M}/_ .]*?))?(?:\s+time)?$/iu.exec(text);
  if (!m) return null;
  const hm = parseClock(m[1]);
  if (!hm) return null;
  const fromTyped = m[2]?.trim() ?? "";
  const toTyped = m[3]?.trim() ?? "";
  // "9am in sf" means: 9am here, in SF. "5pm london" means: London's 5pm, here.
  const inOnly = /\bin\s+\p{L}/iu.test(text.slice(m[1].length)) && !toTyped;
  let from: string | null;
  let to: string | null;
  if (inOnly) {
    from = "local";
    to = zoneOf(fromTyped);
  } else {
    from = fromTyped ? zoneOf(fromTyped) : null;
    to = toTyped ? zoneOf(toTyped) : "local";
  }
  if (!from || !to || from === to) return null;
  const at = wallTime(from, hm[0], hm[1], now);
  // When the clocks go forward an hour is skipped: 2:30 AM never comes that day.
  const wall = new Date(at + offsetMin(from, at) * 60_000);
  const skipped = wall.getUTCHours() !== hm[0] || wall.getUTCMinutes() !== hm[1];
  const fromName = inOnly ? "here" : placeName(from, fromTyped);
  const toName = placeName(to, inOnly ? fromTyped : toTyped);
  return {
    title: `${clock(at, to)}${to === "local" ? "" : ` ${toName}`}${dayNote(at, from, to)}`,
    sub: skipped
      ? `The clocks skip ${dateText(new Date(Date.UTC(2000, 0, 1, hm[0], hm[1])), undefined, { hour: "numeric", minute: "2-digit", timeZone: "UTC" })} ${fromName} that day. ${clock(at, from)} =`
      : `${clock(at, from)} ${fromName} =`,
    copy: clock(at, to),
  };
}

function fmtDiff(min: number): string {
  const h = Math.floor(min / 60);
  const m = min % 60;
  return m ? `${h}h ${m}m` : `${h}h`;
}
