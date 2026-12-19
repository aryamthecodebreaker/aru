/** Rust's marker for a Google account whose sign-in expired or was revoked. */
export const SIGN_IN_AGAIN = "SIGN_IN_AGAIN";

/** Rust's marker for a sign-in where Google left out a permission (an unticked box). */
export const MISSING_PERMISSION = "MISSING_PERMISSION";

export function missingPermission(error: string | null | undefined): boolean {
  return !!error && (error.includes(MISSING_PERMISSION) || /missing a permission/i.test(error));
}

/** Signing in again fixes it: an expired sign-in or a permission left unticked. */
export function needsSignIn(error: string | null | undefined): boolean {
  return !!error && (error.includes(SIGN_IN_AGAIN) || missingPermission(error));
}

/**
 * A sync error as a person should read it. Rust passes some through as
 * markers ("SIGN_IN_AGAIN") or raw network text ("offline: error sending
 * request for url (...)"); neither belongs on screen.
 */
export function friendlySyncError(error: string): string {
  if (error === "CALENDAR_LINK_UNAVAILABLE")
    return "Could not read the calendar link. Unlock your credential store or reconnect the calendar in Settings.";
  if (missingPermission(error))
    return "Google didn't give Aru access to this account's mail or calendar. Sign in again and tick every box (or Select all) on Google's page.";
  if (needsSignIn(error)) return "Google signed Aru out of this account. Sign in again to keep it syncing.";
  if (/^offline:/i.test(error.trim())) return "Can't reach the internet right now. Aru tries again by itself.";
  return error;
}

/**
 * Why "Sign in with Google" didn't finish, in plain words, so a cancelled
 * sign-in, a missing test user, an expired grant and no network don't all
 * look alike. Raw Google text never reaches the screen.
 */
export function friendlyGoogleSignInError(error: string): string {
  const e = error.toLowerCase();
  if (e.includes("access_denied"))
    return "Sign-in was cancelled on Google's page, so nothing was connected. Press Sign in with Google to try again whenever you like.";
  if (e.includes("timed out"))
    return 'The browser sign-in wasn\'t finished. If Google said "Access blocked", add yourself as a test user on the Audience page, then try again.';
  if (missingPermission(error))
    return "A box was left unticked on Google's page, so Aru can't read this account's mail. Press Sign in with Google again and tick every box (or Select all) before Continue.";
  if (needsSignIn(error) || e.includes("invalid_grant"))
    return "Google needs you to sign in again. Press Sign in with Google.";
  if (/^offline:/.test(e.trim()) || e.includes("error sending request") || e.includes("dns") || e.includes("connect"))
    return "Can't reach Google right now. Check your internet connection and try again.";
  if (e.includes("invalid_client") || e.includes("unauthorized_client"))
    return "Google didn't accept the key. Make the key again (last step, Desktop app) and Aru will pick up the new file.";
  if (e.includes("state did not match")) return "That sign-in tab was from an earlier try. Press Sign in with Google again.";
  return "Sign-in didn't finish. Press Sign in with Google to try again.";
}
