/** Links in event text: split text into plain and URL parts, and find a
 *  video-call link (Meet, Zoom, Teams, Webex, Jitsi) in any field. */

const URL_START = /https?:\/\/|\bwww\.(?=[^\s.])/gi;
/** Never part of a link: space, quotes, angle brackets, and the full-width marks that end a sentence. */
const URL_STOP = /[\s<>"“”。、，；：！？）」』】》〉]/;
const IN_WORD = /[\p{L}\p{N}]/u;
const CLOSES: Record<string, string> = { ")": "(", "]": "[" };

/** Where the link body starting at `from` ends. Brackets belong to it only in
 *  pairs, so "Mercury_(planet)" and "http://[::1]/" stay whole while
 *  "(see https://a.com)" leaves the ")". An apostrophe belongs only inside a word. */
function urlEnd(text: string, from: number): number {
  const open: { ch: string; at: number }[] = [];
  let i = from;
  for (; i < text.length && !URL_STOP.test(text[i]); i++) {
    const c = text[i];
    if (c === "(" || c === "[") open.push({ ch: c, at: i });
    else if (c === ")" || c === "]") {
      if (open[open.length - 1]?.ch !== CLOSES[c]) break;
      open.pop();
    } else if (c === "’") break;
    // "O'Connor" is one address, but "example.com's" is an address and an 's.
    else if (c === "'" && !(i > from && IN_WORD.test(text[i - 1]) && IN_WORD.test(text[i + 1] ?? "") && !/^'s(?![\p{L}\p{N}])/iu.test(text.slice(i, i + 3)))) break;
  }
  return open.length ? open[0].at : i;
}

export type Part = { text: string; url?: string };

/** Trailing punctuation is part of the sentence, not the link. */
function trimUrl(u: string): string {
  return u.replace(/[.,;:!?]+$/, "");
}

export function splitLinks(text: string): Part[] {
  const out: Part[] = [];
  let at = 0;
  for (const m of text.matchAll(URL_START)) {
    const start = m.index ?? 0;
    const body = start + m[0].length;
    const end = urlEnd(text, body);
    if (start < at || end === body) continue;
    const raw = trimUrl(text.slice(start, end));
    const url = /^www\./i.test(raw) ? `https://${raw}` : raw;
    if (start > at) out.push({ text: text.slice(at, start) });
    out.push({ text: raw, url });
    at = start + raw.length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

/** The address a saved link keeps: `new URL` encodes a space as %20, and Chrome
 *  refuses an address with a raw space, so save the parsed form. Null if it isn't a web address. */
export function savedLinkUrl(text: string): string | null {
  const t = text.trim();
  try {
    return new URL(/^https?:\/\//i.test(t) ? t : `https://${t}`).href;
  } catch {
    return null;
  }
}

/** Links in a calendar someone else runs can hold anything; only web pages are opened. */
export const isWebUrl = (u: string | undefined): u is string => /^https?:\/\//i.test(u ?? "");

/** Addresses that open a call, not just a page on the same site. */
const CALL = [
  /^https:\/\/meet\.google\.com\/(?:[a-z]{3}-[a-z]{4}-[a-z]{3}\b|lookup\/)/i,
  /^https:\/\/([\w-]+\.)?zoom\.us\/(j|my|w)\//i,
  /^https:\/\/teams\.(microsoft|live)\.com\/(?:l\/meet|meet\/|dl\/launcher)/i,
  /^https:\/\/[\w-]+\.webex\.com\/(?:meet|join|[\w-]+\/j\.php|wbxmjs|webappng|[\w-]+\/meeting)/i,
  /^https:\/\/meet\.jit\.si\/[^/?#]/i,
];
const MEETING = [
  /^https:\/\/meet\.google\.com\/[a-z]/i,
  /^https:\/\/([\w-]+\.)?zoom\.us\/(j|my|w)\//i,
  /^https:\/\/teams\.(microsoft|live)\.com\/[^?#]/i,
  /^https:\/\/[\w-]+\.webex\.com\/[^?#]/i,
  /^https:\/\/meet\.jit\.si\/[^/?#]/i,
];

export function isMeetingUrl(u: string): boolean {
  return MEETING.some((r) => r.test(u));
}

const ENTITIES = new Map([["amp", "&"], ["lt", "<"], ["gt", ">"], ["quot", '"'], ["apos", "'"], ["nbsp", " "]]);

function decodeEntity(match: string, name: string): string {
  const key = name.toLowerCase();
  if (key.startsWith("#")) {
    const code = key.startsWith("#x") ? parseInt(key.slice(2), 16) : parseInt(key.slice(1), 10);
    if (!Number.isInteger(code) || code < 0 || code > 0x10ffff) return match;
    return String.fromCodePoint(code);
  }
  return ENTITIES.get(key) ?? match;
}

/** A real tag or comment: "<" straight before a name, so "50 < 60 > 5" is text. */
const TAG = /<!--[\s\S]*?-->|<[/!]?([a-z][a-z0-9]*)(?=[\s/>])((?:"[^"]*"|'[^']*'|[^'">])*)>/gi;
const ATTR = /([^\s=/>"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+)))?/g;

function hrefIn(attrs: string): string | null {
  for (const m of attrs.matchAll(ATTR)) if (m[1].toLowerCase() === "href") return m[2] ?? m[3] ?? m[4] ?? null;
  return null;
}

/** Calendar HTML -> plain text, keeping the targets of links. */
export function eventDescriptionText(html: string): string {
  return html
    .replace(TAG, (tag: string, name = "", attrs = "") => {
      const n = String(name).toLowerCase();
      if (n === "br") return "\n";
      const href = n === "a" && tag[1] !== "/" ? hrefIn(String(attrs)) : null;
      return href === null ? " " : ` ${href} `;
    })
    .replace(/&(#\d+|#x[0-9a-f]+|[a-z]+);/gi, decodeEntity);
}

/** The event's own call link, else the first meeting link in its title,
 *  location or description. */
export function meetingUrl(e: { meet?: string; title?: string; location?: string; description?: string }): string {
  if (isWebUrl(e.meet)) return e.meet;
  // The description is HTML: its links have "&amp;" where the address has "&".
  const urls = [e.location ?? "", e.title ?? "", eventDescriptionText(e.description ?? "")]
    .flatMap(splitLinks)
    .flatMap((p) => p.url ?? []);
  return urls.find((u) => CALL.some((r) => r.test(u))) ?? urls.find(isMeetingUrl) ?? "";
}
