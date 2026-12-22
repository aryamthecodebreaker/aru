// What Aru can honestly say about unread mail. Pure, so Home, the Mail panel
// and the ticker all tell the same story and it can be tested.
//
// A zero only means "read" when the check behind it succeeded: an account
// whose check failed (signed out, offline) is unchecked, not empty.
import type { Account, Unread } from "./api";

export type MailSummary = {
  /** none: no accounts. checking: no answer yet. ok: every account checked.
   *  partial: some checked, some failed. unavailable: none could be checked. */
  state: "none" | "checking" | "ok" | "partial" | "unavailable";
  /** Unread in Primary across the accounts that were checked. */
  total: number;
  /** Accounts whose latest check succeeded. */
  checked: number;
  /** Configured accounts. */
  expected: number;
  /** Accounts that need attention (signed out or failed to check). */
  failing: string[];
  /** Newest time (ms) any failing account was last checked fine, if ever. */
  lastGood: number | null;
};

/**
 * @param accounts the configured accounts (removed ones never count)
 * @param unread the latest check, one row per account; null before any answer
 * @param lastGood ms time each account last checked fine
 */
export function summarizeUnread(accounts: Pick<Account, "email" | "needs_auth">[] | null, unread: Unread[] | null, lastGood: Record<string, number> = {}): MailSummary {
  // Without the account list, trust the rows themselves (the ticker in tests).
  const list = accounts ?? (unread ?? []).map((u) => ({ email: u.account, needs_auth: false }));
  // Mail servers treat addresses case-insensitively, and the provider may
  // echo a different case than the one saved in settings.
  const byEmail = new Map(list.map((a) => [a.email.toLowerCase(), a.email]));
  const emails = [...byEmail.keys()];
  const empty = { total: 0, checked: 0, expected: emails.length, failing: [] as string[], lastGood: null };
  if (!emails.length) return { state: "none", ...empty };
  if (!unread) return { state: "checking", ...empty };
  const rows = new Map<string, Unread>();
  for (const u of unread) {
    const key = u.account.toLowerCase();
    if (!rows.has(key)) rows.set(key, u);
  }
  const signedOut = new Set(list.filter((a) => a.needs_auth).map((a) => a.email.toLowerCase()));
  let total = 0;
  let checked = 0;
  const failing: string[] = [];
  const pending: string[] = [];
  for (const e of emails) {
    const u = rows.get(e);
    if (signedOut.has(e) || u?.error) failing.push(byEmail.get(e) ?? e);
    else if (!u) pending.push(e); // added since the last check
    else {
      checked++;
      total += u.primary;
    }
  }
  const good = new Map(Object.entries(lastGood).map(([email, at]) => [email.toLowerCase(), at]));
  const times = failing.map((e) => good.get(e.toLowerCase())).filter((t): t is number => t != null);
  const out = { total, checked, expected: emails.length, failing, lastGood: times.length ? Math.max(...times) : null };
  if (checked === emails.length) return { state: "ok", ...out };
  if (!checked) return { state: failing.length ? "unavailable" : "checking", ...out };
  return { state: "partial", ...out };
}

/** "1 account" / "2 accounts". */
export const accountsWord = (n: number) => (n === 1 ? "1 account" : `${n} accounts`);

/** The big readout and the line under it, for Home and the Mail panel.
 *  `led` is null when there is no number worth showing. */
export function mailCopy(s: MailSummary, clock: (ms: number) => string): { led: string | null; label: string; line: string } {
  const attention = `${accountsWord(s.failing.length)} need${s.failing.length === 1 ? "s" : ""} attention`;
  switch (s.state) {
    case "none":
      return { led: null, label: "No email added", line: "Connect your email to see new mail here." };
    case "checking":
      return { led: null, label: "Checking mail", line: "Checking mail…" };
    case "unavailable":
      return {
        led: null,
        label: "Mail unavailable",
        line: s.lastGood != null ? `Mail unavailable · last checked ${clock(s.lastGood)} · ${attention}` : `Mail unavailable · ${attention}`,
      };
    case "partial":
      return { led: String(s.total), label: `${s.total} unread, ${s.checked} of ${s.expected} accounts checked`, line: `unread · ${s.checked} of ${s.expected} checked${s.failing.length ? ` · ${attention}` : ""}` };
    case "ok":
      return s.total
        ? { led: String(s.total), label: `${s.total} unread`, line: `unread across ${accountsWord(s.expected)}` }
        : { led: "ALL READ", label: `Primary clear, ${accountsWord(s.expected)} checked`, line: `Primary clear · ${accountsWord(s.expected)} checked` };
  }
}

/** The closed pill's mail reading, or null for none. */
export function mailTicker(s: MailSummary): string | null {
  switch (s.state) {
    case "none":
    case "checking":
      return null;
    case "unavailable":
      return "MAIL UNAVAILABLE";
    case "partial":
      return `${s.total} UNREAD · ${s.checked} OF ${s.expected}`;
    case "ok":
      return s.total ? `${s.total} UNREAD` : "INBOX CLEAR";
  }
}
