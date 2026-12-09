// Remote content in email: images, backgrounds and fonts can all be tracking
// beacons. Pure helpers so they can be tested.

const REMOTE = /(?:\b(?:src|background|srcset|poster)\s*=\s*["']?\s*(?:https?:)?\/\/)|(?:url\(\s*["']?\s*(?:https?:)?\/\/)/i;

/** True when the email would fetch anything from the internet when shown. */
export function hasRemoteContent(html: string): boolean {
  return REMOTE.test(html);
}

/** Content-Security-Policy for the email frame. Blocked: only inline styles
 *  and embedded (data:) images. Loaded: remote images and fonts too. Never
 *  scripts, frames, forms or network requests. */
export function mailCsp(loadRemote: boolean): string {
  const media = loadRemote ? "data: cid: https: http:" : "data: cid:";
  return `default-src 'none'; style-src 'unsafe-inline'; img-src ${media}; font-src ${media}; media-src 'none'; form-action 'none'`;
}
