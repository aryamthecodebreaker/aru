/** "1" keeps Aru out of screen sharing, "0" was asked and wants it shown,
 *  unset was never asked. Aru is shown unless it's "1" (share.rs). */
export const SHARE_HIDE_KEY = "share.hide";

/** Ask once, about a call you can join, and only where the answer works. */
export const shouldAskShare = (saved: string | undefined, canHide: boolean, calls: number) => canHide && calls > 0 && saved !== "0" && saved !== "1";
