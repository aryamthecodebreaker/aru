/** Links in event text: split text into plain and URL parts, and find a
 *  video-call link (Meet, Zoom, Teams, Webex, Jitsi) in any field. */

// A URL body is anything but space and quotes, or one level of balanced ( ),
// so Wikipedia-style "Mercury_(planet)" stays whole while "(see https://a.com)" does not take the ")".
const URL_RE = /(?:https?:\/\/|\bwww\.(?=[^\s.]))(?:[^\s<>"'()\]’“”]|\([^\s<>"'()\]’“”]*\))+/gi;

export type Part = { text: string; url?: string };

/** Trailing punctuation is part of the sentence, not the link. */
function trimUrl(u: string): string {
  return u.replace(/[.,;:!?]+$/, "");
}

export function splitLinks(text: string): Part[] {
  const out: Part[] = [];
  let at = 0;
  for (const m of text.matchAll(URL_RE)) {
    const raw = trimUrl(m[0]);
    const url = /^www\./i.test(raw) ? `https://${raw}` : raw;
    const i = m.index ?? 0;
    if (i > at) out.push({ text: text.slice(at, i) });
    out.push({ text: raw, url });
    at = i + raw.length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

/** Links in a calendar someone else runs can hold anything; only web pages are opened. */
export const isWebUrl = (u: string | undefined): u is string => /^https?:\/\//i.test(u ?? "");

const MEETING = [
  /^https:\/\/meet\.google\.com\/[a-z]/i,
  /^https:\/\/([\w-]+\.)?zoom\.us\/(j|my|w)\//i,
  /^https:\/\/teams\.(microsoft|live)\.com\//i,
  /^https:\/\/[\w-]+\.webex\.com\//i,
  /^https:\/\/meet\.jit\.si\//i,
];

export function isMeetingUrl(u: string): boolean {
  return MEETING.some((r) => r.test(u));
}

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };

function decodeEntity(match: string, name: string): string {
  const key = name.toLowerCase();
  if (key.startsWith("#")) {
    const code = key.startsWith("#x") ? parseInt(key.slice(2), 16) : parseInt(key.slice(1), 10);
    if (!Number.isInteger(code) || code < 0 || code > 0x10ffff) return match;
    return String.fromCodePoint(code);
  }
  return ENTITIES[key] ?? match;
}

/** Calendar HTML -> plain text, keeping the targets of links. */
export function eventDescriptionText(html: string): string {
  return html
    .replace(/<a\s[^>]*href=(?:"([^"]*)"|'([^']*)')[^>]*>/gi, (_tag, double, single) => ` ${double ?? single} `)
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<[^>]+>/g, " ")
    .replace(/&(#\d+|#x[0-9a-f]+|[a-z]+);/gi, decodeEntity);
}

/** The event's own call link, else the first meeting link in its title,
 *  location or description. */
export function meetingUrl(e: { meet?: string; title?: string; location?: string; description?: string }): string {
  if (isWebUrl(e.meet)) return e.meet;
  for (const t of [e.location, e.title, e.description]) {
    for (const p of splitLinks(t ?? "")) if (p.url && isMeetingUrl(p.url)) return p.url;
  }
  return "";
}
