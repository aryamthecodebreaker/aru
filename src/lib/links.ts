/** Links in event text: split text into plain and URL parts, and find a
 *  video-call link (Meet, Zoom, Teams, Webex, Jitsi) in any field. */

const URL_RE = /https?:\/\/[^\s<>"'()\]’“”]+/gi;

export type Part = { text: string; url?: string };

/** Trailing punctuation is part of the sentence, not the link. */
function trimUrl(u: string): string {
  return u.replace(/[.,;:!?]+$/, "");
}

export function splitLinks(text: string): Part[] {
  const out: Part[] = [];
  let at = 0;
  for (const m of text.matchAll(URL_RE)) {
    const url = trimUrl(m[0]);
    const i = m.index ?? 0;
    if (i > at) out.push({ text: text.slice(at, i) });
    out.push({ text: url, url });
    at = i + url.length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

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

/** The event's own call link, else the first meeting link in its title,
 *  location or description. */
export function meetingUrl(e: { meet?: string; title?: string; location?: string; description?: string }): string {
  if (e.meet) return e.meet;
  for (const t of [e.location, e.title, e.description]) {
    for (const p of splitLinks(t ?? "")) if (p.url && isMeetingUrl(p.url)) return p.url;
  }
  return "";
}
