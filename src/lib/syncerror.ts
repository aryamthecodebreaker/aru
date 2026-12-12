/** Rust's marker for a Google account whose sign-in expired or was revoked. */
export const SIGN_IN_AGAIN = "SIGN_IN_AGAIN";

export function needsSignIn(error: string | null | undefined): boolean {
  return !!error && error.includes(SIGN_IN_AGAIN);
}

/**
 * A sync error as a person should read it. Rust passes some through as
 * markers ("SIGN_IN_AGAIN") or raw network text ("offline: error sending
 * request for url (...)"); neither belongs on screen.
 */
export function friendlySyncError(error: string): string {
  if (needsSignIn(error)) return "Google signed Aru out of this account. Sign in again to keep it syncing.";
  if (/^offline:/i.test(error.trim())) return "Can't reach the internet right now. Aru tries again by itself.";
  return error;
}
