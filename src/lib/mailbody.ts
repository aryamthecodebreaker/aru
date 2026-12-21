// Remote content in email: images, backgrounds and fonts can all be tracking
// beacons. Pure helpers so they can be tested.

const URL_START = String.raw`(?:(?:https?):)?//`;
const REMOTE_ATTR = new RegExp(String.raw`\b(?:src|background|poster)\s*=\s*["']?\s*${URL_START}`, "i");
const SVG_HREF = new RegExp(String.raw`<(?:image|use|feImage)\b[^>]*\b(?:xlink:)?href\s*=\s*["']?\s*${URL_START}`, "i");
const CSS_URL = new RegExp(String.raw`\burl\(\s*["']?\s*${URL_START}`, "i");
const CSS_IMPORT = new RegExp(String.raw`@import\s+(?:url\(\s*)?["']?\s*${URL_START}`, "i");
const IMAGE_SET = new RegExp(String.raw`\bimage-set\s*\([^)]*${URL_START}`, "i");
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

/** True when the email would fetch anything from the internet when shown. */
export function hasRemoteContent(html: string): boolean {
  const text = decodeEntities(html);
  if (REMOTE_ATTR.test(text) || SVG_HREF.test(text) || CSS_URL.test(text) || CSS_IMPORT.test(text) || IMAGE_SET.test(text)) return true;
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
