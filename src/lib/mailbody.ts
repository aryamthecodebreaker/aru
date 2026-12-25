// Remote content in email: images, backgrounds and fonts can all be tracking
// beacons. Pure helpers so they can be tested.

const URL_START = String.raw`(?:(?:https?):)?//`;
// Blank space is only taken once, not on both sides of an optional quote: two
// takers in a row try every way to share a long run, which froze the window.
const QUOTE = String.raw`\s*(?:["']\s*)?`;
const REMOTE_ATTR = new RegExp(String.raw`\b(?:src|background|poster)\s*=${QUOTE}${URL_START}`, "i");
const CSS_URL = new RegExp(String.raw`\burl\(${QUOTE}${URL_START}`, "i");
const CSS_IMPORT = new RegExp(String.raw`@import\s+(?:url\(\s*)?(?:["']\s*)?${URL_START}`, "i");
const SVG_TAG = /<(?:image|use|feImage)\b/i;
const HREF = new RegExp(String.raw`\b(?:xlink:)?href\s*=${QUOTE}${URL_START}`, "i");
const IMAGE_SET = /\bimage-set\s*\(/i;
const SRCSET = /\bsrcset\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi;
const SRCSET_REMOTE = /(?:^|,)\s*(?:(?:https?):)?\/\//i;
const NAMED_ENTITIES: Record<string, string> = { amp: "&", colon: ":", sol: "/", period: "." };

/** Decode the entities that can hide a URL inside an attribute or a style. */
function decodeEntities(html: string): string {
  return html.replace(/&(?:#(\d+)|#x([\da-f]+)|([a-z]+));/gi, (whole, decimal, hex, name) => {
    const code = decimal ? Number(decimal) : hex ? parseInt(hex, 16) : undefined;
    if (code !== undefined && code <= 0x10ffff) return String.fromCodePoint(code);
    return NAMED_ENTITIES[String(name).toLowerCase()] ?? whole;
  });
}

/** True when `inside` comes after `open` with no `end` between them. Reads each
 *  part once, however many times `open` is repeated in it. */
function opensWith(text: string, open: RegExp, end: string, inside: RegExp): boolean {
  if (!open.test(text)) return false;
  return text.split(end).some((part) => {
    const at = open.exec(part);
    return !!at && inside.test(part.slice(at.index + at[0].length));
  });
}

/** True when the email would fetch anything from the internet when shown. */
export function hasRemoteContent(html: string): boolean {
  const text = decodeEntities(html);
  if (REMOTE_ATTR.test(text) || CSS_URL.test(text) || CSS_IMPORT.test(text)) return true;
  if (opensWith(text, SVG_TAG, ">", HREF) || opensWith(text, IMAGE_SET, ")", /\/\//)) return true;
  for (const match of text.matchAll(SRCSET)) {
    const candidates = match[1] ?? match[2] ?? match[3] ?? "";
    if (SRCSET_REMOTE.test(candidates)) return true;
  }
  return false;
}

/** Content-Security-Policy for the email frame. Blocked: only inline styles
 *  and embedded (data:) images. Loaded: remote images and fonts too. Never
 *  scripts, frames, forms or network requests. */
export function mailCsp(loadRemote: boolean): string {
  const media = loadRemote ? "data: cid: https: http:" : "data: cid:";
  return `default-src 'none'; style-src 'unsafe-inline'; img-src ${media}; font-src ${media}; media-src 'none'; form-action 'none'`;
}
