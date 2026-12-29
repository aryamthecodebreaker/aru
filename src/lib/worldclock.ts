// World clock: countries and their time zones, search, and the maths behind
// the World clock tool and the command bar's "india to usa" answers.
// Pure functions, no network: every zone comes from the OS's own time zone
// data through Intl.

import { dateFormat, dateText } from "./intl";

/** One clock: a zone plus the words people know it by. */
export type Place = {
  zone: string;
  /** Country (or the city when there's no country): "United States". */
  name: string;
  /** City inside a country with several zones, or the main city: "New York". */
  city: string;
};

type Country = { name: string; words: string[]; zones: [zone: string, city: string][] };

// The first zone is the one meant when someone says just the country.
// Multi-zone countries list their main cities so "america" offers each.
export const COUNTRIES: Country[] = [
  { name: "India", words: ["india", "bharat", "hindustan", "ist"], zones: [["Asia/Kolkata", "New Delhi"]] },
  {
    name: "United States",
    words: ["united states", "usa", "us", "america", "united states of america", "states"],
    zones: [
      ["America/New_York", "New York"],
      ["America/Chicago", "Chicago"],
      ["America/Denver", "Denver"],
      ["America/Phoenix", "Phoenix"],
      ["America/Los_Angeles", "Los Angeles"],
      ["America/Anchorage", "Anchorage"],
      ["Pacific/Honolulu", "Honolulu"],
    ],
  },
  { name: "United Kingdom", words: ["united kingdom", "uk", "britain", "great britain", "england", "scotland", "wales"], zones: [["Europe/London", "London"]] },
  {
    name: "Canada",
    words: ["canada"],
    zones: [
      ["America/Toronto", "Toronto"],
      ["America/Vancouver", "Vancouver"],
      ["America/Edmonton", "Calgary"],
      ["America/Winnipeg", "Winnipeg"],
      ["America/Halifax", "Halifax"],
      ["America/St_Johns", "St. John's"],
    ],
  },
  {
    name: "Australia",
    words: ["australia"],
    zones: [
      ["Australia/Sydney", "Sydney"],
      ["Australia/Melbourne", "Melbourne"],
      ["Australia/Brisbane", "Brisbane"],
      ["Australia/Adelaide", "Adelaide"],
      ["Australia/Perth", "Perth"],
      ["Australia/Darwin", "Darwin"],
    ],
  },
  { name: "Germany", words: ["germany", "deutschland"], zones: [["Europe/Berlin", "Berlin"]] },
  { name: "France", words: ["france"], zones: [["Europe/Paris", "Paris"]] },
  { name: "UAE", words: ["united arab emirates", "uae", "emirates", "dubai"], zones: [["Asia/Dubai", "Dubai"]] },
  { name: "Singapore", words: ["singapore"], zones: [["Asia/Singapore", "Singapore"]] },
  { name: "China", words: ["china", "prc"], zones: [["Asia/Shanghai", "Beijing"]] },
  { name: "Japan", words: ["japan", "nippon"], zones: [["Asia/Tokyo", "Tokyo"]] },
  { name: "South Korea", words: ["south korea", "korea"], zones: [["Asia/Seoul", "Seoul"]] },
  { name: "Saudi Arabia", words: ["saudi arabia", "saudi", "ksa"], zones: [["Asia/Riyadh", "Riyadh"]] },
  { name: "Qatar", words: ["qatar"], zones: [["Asia/Qatar", "Doha"]] },
  { name: "Kuwait", words: ["kuwait"], zones: [["Asia/Kuwait", "Kuwait City"]] },
  { name: "Oman", words: ["oman"], zones: [["Asia/Muscat", "Muscat"]] },
  { name: "Bahrain", words: ["bahrain"], zones: [["Asia/Bahrain", "Manama"]] },
  { name: "Israel", words: ["israel"], zones: [["Asia/Jerusalem", "Jerusalem"]] },
  { name: "Turkey", words: ["turkey", "turkiye", "türkiye"], zones: [["Europe/Istanbul", "Istanbul"]] },
  { name: "Pakistan", words: ["pakistan"], zones: [["Asia/Karachi", "Karachi"]] },
  { name: "Bangladesh", words: ["bangladesh"], zones: [["Asia/Dhaka", "Dhaka"]] },
  { name: "Nepal", words: ["nepal"], zones: [["Asia/Kathmandu", "Kathmandu"]] },
  { name: "Sri Lanka", words: ["sri lanka", "lanka"], zones: [["Asia/Colombo", "Colombo"]] },
  { name: "Bhutan", words: ["bhutan"], zones: [["Asia/Thimphu", "Thimphu"]] },
  { name: "Maldives", words: ["maldives"], zones: [["Indian/Maldives", "Malé"]] },
  { name: "Afghanistan", words: ["afghanistan"], zones: [["Asia/Kabul", "Kabul"]] },
  { name: "Iran", words: ["iran"], zones: [["Asia/Tehran", "Tehran"]] },
  { name: "Thailand", words: ["thailand"], zones: [["Asia/Bangkok", "Bangkok"]] },
  { name: "Malaysia", words: ["malaysia"], zones: [["Asia/Kuala_Lumpur", "Kuala Lumpur"]] },
  {
    name: "Indonesia",
    words: ["indonesia"],
    zones: [
      ["Asia/Jakarta", "Jakarta"],
      ["Asia/Makassar", "Bali"],
      ["Asia/Jayapura", "Jayapura"],
    ],
  },
  { name: "Philippines", words: ["philippines"], zones: [["Asia/Manila", "Manila"]] },
  { name: "Vietnam", words: ["vietnam", "viet nam"], zones: [["Asia/Ho_Chi_Minh", "Ho Chi Minh City"]] },
  { name: "Hong Kong", words: ["hong kong", "hk"], zones: [["Asia/Hong_Kong", "Hong Kong"]] },
  { name: "Taiwan", words: ["taiwan"], zones: [["Asia/Taipei", "Taipei"]] },
  { name: "New Zealand", words: ["new zealand", "nz"], zones: [["Pacific/Auckland", "Auckland"]] },
  {
    name: "Russia",
    words: ["russia"],
    zones: [
      ["Europe/Moscow", "Moscow"],
      ["Asia/Yekaterinburg", "Yekaterinburg"],
      ["Asia/Novosibirsk", "Novosibirsk"],
      ["Asia/Vladivostok", "Vladivostok"],
    ],
  },
  { name: "Ukraine", words: ["ukraine"], zones: [["Europe/Kyiv", "Kyiv"]] },
  { name: "Poland", words: ["poland"], zones: [["Europe/Warsaw", "Warsaw"]] },
  { name: "Netherlands", words: ["netherlands", "holland"], zones: [["Europe/Amsterdam", "Amsterdam"]] },
  { name: "Belgium", words: ["belgium"], zones: [["Europe/Brussels", "Brussels"]] },
  { name: "Switzerland", words: ["switzerland"], zones: [["Europe/Zurich", "Zurich"]] },
  { name: "Austria", words: ["austria"], zones: [["Europe/Vienna", "Vienna"]] },
  { name: "Italy", words: ["italy"], zones: [["Europe/Rome", "Rome"]] },
  { name: "Spain", words: ["spain", "españa"], zones: [["Europe/Madrid", "Madrid"]] },
  { name: "Portugal", words: ["portugal"], zones: [["Europe/Lisbon", "Lisbon"]] },
  { name: "Ireland", words: ["ireland"], zones: [["Europe/Dublin", "Dublin"]] },
  { name: "Sweden", words: ["sweden"], zones: [["Europe/Stockholm", "Stockholm"]] },
  { name: "Norway", words: ["norway"], zones: [["Europe/Oslo", "Oslo"]] },
  { name: "Denmark", words: ["denmark"], zones: [["Europe/Copenhagen", "Copenhagen"]] },
  { name: "Finland", words: ["finland"], zones: [["Europe/Helsinki", "Helsinki"]] },
  { name: "Greece", words: ["greece"], zones: [["Europe/Athens", "Athens"]] },
  { name: "Egypt", words: ["egypt"], zones: [["Africa/Cairo", "Cairo"]] },
  { name: "Nigeria", words: ["nigeria"], zones: [["Africa/Lagos", "Lagos"]] },
  { name: "Kenya", words: ["kenya"], zones: [["Africa/Nairobi", "Nairobi"]] },
  { name: "South Africa", words: ["south africa"], zones: [["Africa/Johannesburg", "Johannesburg"]] },
  { name: "Morocco", words: ["morocco"], zones: [["Africa/Casablanca", "Casablanca"]] },
  {
    name: "Brazil",
    words: ["brazil", "brasil"],
    zones: [
      ["America/Sao_Paulo", "São Paulo"],
      ["America/Manaus", "Manaus"],
    ],
  },
  { name: "Argentina", words: ["argentina"], zones: [["America/Argentina/Buenos_Aires", "Buenos Aires"]] },
  { name: "Chile", words: ["chile"], zones: [["America/Santiago", "Santiago"]] },
  { name: "Colombia", words: ["colombia"], zones: [["America/Bogota", "Bogotá"]] },
  { name: "Peru", words: ["peru"], zones: [["America/Lima", "Lima"]] },
  {
    name: "Mexico",
    words: ["mexico", "méxico"],
    zones: [
      ["America/Mexico_City", "Mexico City"],
      ["America/Cancun", "Cancún"],
      ["America/Tijuana", "Tijuana"],
    ],
  },
];

/** The ten clocks the tool starts with: where most of the world's calls and family are. */
export const TOP_PLACES: Place[] = [
  { zone: "America/New_York", name: "United States", city: "New York" },
  { zone: "America/Los_Angeles", name: "United States", city: "Los Angeles" },
  { zone: "Europe/London", name: "United Kingdom", city: "London" },
  { zone: "Europe/Berlin", name: "Germany", city: "Berlin" },
  { zone: "Asia/Dubai", name: "UAE", city: "Dubai" },
  { zone: "Asia/Singapore", name: "Singapore", city: "Singapore" },
  { zone: "Asia/Shanghai", name: "China", city: "Beijing" },
  { zone: "Asia/Tokyo", name: "Japan", city: "Tokyo" },
  { zone: "Australia/Sydney", name: "Australia", city: "Sydney" },
  { zone: "America/Toronto", name: "Canada", city: "Toronto" },
];

const INDIA: Place = { zone: "Asia/Kolkata", name: "India", city: "New Delhi" };

// Old names some systems still report.
const LEGACY: Record<string, string> = {
  "Asia/Calcutta": "Asia/Kolkata",
  "Asia/Katmandu": "Asia/Kathmandu",
  "Asia/Saigon": "Asia/Ho_Chi_Minh",
  "Europe/Kiev": "Europe/Kyiv",
  "Asia/Rangoon": "Asia/Yangon",
  "US/Eastern": "America/New_York",
  "US/Pacific": "America/Los_Angeles",
  "US/Central": "America/Chicago",
};
export const canonical = (zone: string) => LEGACY[zone] ?? zone;

const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9/ ]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();

/** "Asia/Kolkata" -> its country entry, if Aru knows it. */
export function placeOfZone(zone: string): Place {
  const z = canonical(zone);
  for (const c of COUNTRIES) {
    const hit = c.zones.find(([cz]) => cz === z);
    if (hit) return { zone: z, name: c.name, city: hit[1] };
  }
  const city = z.split("/").pop()!.replace(/_/g, " ");
  return { zone: z, name: city, city };
}

/** Where this computer is. */
export function herePlace(): Place {
  let z = "";
  try {
    z = Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
  } catch {
    /* fall through */
  }
  return z ? placeOfZone(z) : INDIA;
}

let IANA: { zone: string; key: string }[] | null = null;
function ianaList() {
  if (IANA) return IANA;
  let all: string[] = [];
  try {
    all = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.("timeZone") ?? [];
  } catch {
    all = [];
  }
  IANA = all.map((zone) => ({ zone, key: fold(zone.split("/").pop()!.replace(/_/g, " ")) }));
  return IANA;
}

/** Folds a country's names the same way as the query, so "España" works as "espana". */
const namedBy = (c: Country, w: string) => c.words.some((word) => fold(word) === w) || fold(c.name) === w;

/** The zone a country word means on its own: "america" -> New York. */
export function countryZone(word: string): string | null {
  const w = fold(word);
  if (!w) return null;
  const c = COUNTRIES.find((x) => namedBy(x, w));
  return c ? c.zones[0][0] : null;
}

/** Places matching what was typed: countries (every zone of a big one),
 *  their cities, then any city the OS knows a zone for. */
export function searchPlaces(q: string, limit = 8): Place[] {
  const w = fold(q);
  if (!w) return [];
  const out: Place[] = [];
  const seen = new Set<string>();
  const add = (p: Place) => {
    const k = `${p.zone}|${p.city}`;
    if (!seen.has(k)) {
      seen.add(k);
      out.push(p);
    }
  };
  const starts = (s: string) => s.startsWith(w) || s.split(" ").some((part) => part.startsWith(w));
  const startsWord = (word: string) => {
    const f = fold(word);
    return f.length > 2 && f.startsWith(w);
  };
  // 1. exact country words ("us", "uk", "uae"), 2. prefixes, 3. cities.
  const exact = COUNTRIES.filter((c) => namedBy(c, w));
  const prefix = w.length >= 2 ? COUNTRIES.filter((c) => !exact.includes(c) && (starts(fold(c.name)) || c.words.some(startsWord))) : [];
  for (const c of [...exact, ...prefix]) for (const [zone, city] of c.zones) add({ zone, name: c.name, city });
  for (const c of COUNTRIES) for (const [zone, city] of c.zones) if (starts(fold(city))) add({ zone, name: c.name, city });
  if (w.length >= 3) for (const z of ianaList()) if (z.key.startsWith(w)) add(placeOfZone(z.zone));
  return out.slice(0, limit);
}

// ---------------------------------------------------------------- maths

/** Minutes the zone is ahead of UTC at instant `ms`. */
export function offsetAt(zone: string, ms: number): number {
  const p = Object.fromEntries(
    dateFormat("en-US", { timeZone: zone, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric" })
      .formatToParts(new Date(ms))
      .map((x) => [x.type, x.value]),
  );
  const asUtc = Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour % 24, +p.minute);
  return Math.round((asUtc - Math.floor(ms / 60_000) * 60_000) / 60_000);
}

/** "+5h 30m", "−10h", "Same time". */
export function diffLabel(min: number): string {
  if (min === 0) return "Same time";
  const a = Math.abs(min);
  const h = Math.floor(a / 60);
  const m = a % 60;
  return `${min > 0 ? "+" : "−"}${h ? `${h}h` : ""}${h && m ? " " : ""}${m ? `${m}m` : ""}`;
}

/** Hour and minute on the wall in `zone`. */
export function wallClock(zone: string, ms: number): { h: number; m: number } {
  const local = new Date(ms + offsetAt(zone, ms) * 60_000);
  return { h: local.getUTCHours(), m: local.getUTCMinutes() };
}

/** How many days the calendar in `to` is ahead of the one in `from`. The far
 *  sides of the date line can be two apart. */
export function daysApart(ms: number, from: string, to: string): number {
  const day = (z: string) => Math.floor((ms + offsetAt(z, ms) * 60_000) / 86_400_000);
  return day(to) - day(from);
}

/** "Today", "Tomorrow", "In 2 days" there, compared with the day in `from`. */
export function dayWord(ms: number, from: string, to: string): string {
  const d = daysApart(ms, from, to);
  if (Math.abs(d) > 1) return d > 0 ? `In ${d} days` : `${-d} days ago`;
  return d > 0 ? "Tomorrow" : d < 0 ? "Yesterday" : "Today";
}

/** What the hour means for calling someone there. */
export function partOfDay(h: number): "night" | "morning" | "work" | "evening" {
  if (h < 7 || h >= 22) return "night";
  if (h < 9) return "morning";
  if (h < 18) return "work";
  return "evening";
}

/** The instant the wall clock in `zone` shows h:m, on the day it is there at `now`. */
export function atWallTime(zone: string, h: number, m: number, now: number): number {
  const off = offsetAt(zone, now);
  const there = new Date(now + off * 60_000);
  let guess = Date.UTC(there.getUTCFullYear(), there.getUTCMonth(), there.getUTCDate(), h, m) - off * 60_000;
  const off2 = offsetAt(zone, guess);
  if (off2 !== off) guess += (off - off2) * 60_000;
  return guess;
}

/** "4:35 PM" in that zone, in the user's own 12/24-hour style. */
export function timeIn(zone: string, ms: number, hour12?: boolean): string {
  return dateText(new Date(ms), undefined, { hour: "numeric", minute: "2-digit", timeZone: zone, hour12 });
}

/** "Fri 18 Dec" there. */
export function dateIn(zone: string, ms: number): string {
  return dateText(new Date(ms), "en-GB", { weekday: "short", day: "numeric", month: "short", timeZone: zone });
}

const SHORT: Record<string, string> = { "United States": "USA", "United Kingdom": "UK", "South Korea": "S. Korea", "New Zealand": "NZ" };
/** Name that fits on a small card: "USA", "UK". */
export const shortName = (name: string) => SHORT[name] ?? name;

/** Short label for a place: "New York" for a country with several zones, else the country. */
export function placeLabel(p: Place): string {
  const c = COUNTRIES.find((x) => x.name === p.name);
  return c && c.zones.length > 1 ? `${p.name} · ${p.city}` : p.name;
}

/** One line per clock, for pasting into a chat: "4:35 PM India = 6:05 AM New York, ...". */
export function shareText(from: Place, places: Place[], at: number): string {
  const lines = [`${timeIn(from.zone, at)} ${placeLabel(from)} (${dateIn(from.zone, at)})`];
  const seen = new Set([`${from.zone}/${from.city}`]);
  for (const p of places) {
    const key = `${p.zone}/${p.city}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const dw = dayWord(at, from.zone, p.zone);
    lines.push(`${timeIn(p.zone, at)} ${placeLabel(p)}${dw === "Today" ? "" : ` (${dw.toLowerCase()})`}`);
  }
  return lines.join("\n");
}
