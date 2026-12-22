// The newest unread mail, kept ready for the Mail panel and Home. It loads in
// the background when a mail check finds something new, so opening Mail shows
// the list at once instead of starting a download. Held in memory only.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Account, type MailPage, type MessageSummary, type Unread } from "../lib/api";
import type { MailSummary } from "../lib/mailsummary";

/** How many the Mail panel has room for. */
export const LATEST_MAX = 6;
const QUERY = "in:inbox category:primary is:unread";
/** Opening Mail again within this time shows what's already loaded. */
const FRESH_MS = 20_000;

export type LatestMail = {
  /** Newest first; null until the first list arrives. */
  messages: MessageSummary[] | null;
  /** Some accounts didn't answer the last load. */
  failed: boolean;
  loading: boolean;
  /** Load again, unless the list is only seconds old. `force` always loads. */
  refresh: (force?: boolean) => void;
};

/** Accounts whose mail can be listed right now. */
export function listable(accounts: Pick<Account, "email" | "needs_auth">[], mail: Pick<MailSummary, "failing">): string[] {
  return accounts.filter((a) => !a.needs_auth && !mail.failing.includes(a.email)).map((a) => a.email);
}

/** Changes when a mail check found something the loaded list can't show yet. */
export function mailKey(emails: string[], unread: Pick<Unread, "account" | "primary">[]): string {
  return JSON.stringify(emails.map((e) => [e, unread.find((u) => u.account === e)?.primary ?? null]));
}

/** A new page over the last one: an account that failed to answer keeps the
 *  messages it had, and removed accounts drop out. */
export function mergeLatest(before: MessageSummary[], page: Pick<MailPage, "messages" | "errors">, asked: string[], accounts: string[]): MessageSummary[] {
  const answered = new Set(asked.filter((e) => !(e in page.errors)));
  const kept = before.filter((m) => accounts.includes(m.account) && !answered.has(m.account));
  return [...page.messages, ...kept].sort((a, b) => b.date - a.date);
}

export function useLatestMail(accounts: Account[], mail: MailSummary, unread: Unread[]): LatestMail {
  const emails = listable(accounts, mail);
  const [state, setState] = useState<Omit<LatestMail, "refresh">>({ messages: null, failed: false, loading: false });
  const now = useRef({ emails, all: accounts.map((a) => a.email) });
  now.current = { emails, all: accounts.map((a) => a.email) };
  const seq = useRef(0);
  const startedAt = useRef(0);

  const refresh = useCallback((force = false) => {
    if (!force && Date.now() - startedAt.current < FRESH_MS) return;
    const { emails, all } = now.current;
    if (!emails.length) return;
    const n = ++seq.current;
    startedAt.current = Date.now();
    setState((s) => ({ ...s, loading: true }));
    api
      .mailList(emails, QUERY, {}, LATEST_MAX)
      .then((page) => {
        if (n !== seq.current) return;
        setState((s) => ({ messages: mergeLatest(s.messages ?? [], page, emails, all), failed: emails.some((e) => e in page.errors), loading: false }));
      })
      .catch(() => {
        if (n === seq.current) setState((s) => ({ ...s, failed: true, loading: false }));
      });
  }, []);

  // Wait for the first check, so a signed-out account isn't asked for its list.
  const checked = mail.state !== "none" && mail.state !== "checking";
  const key = mailKey(emails, unread);
  useEffect(() => {
    if (checked) refresh(true);
  }, [checked, key, refresh]);

  return { ...state, messages: state.messages && state.messages.filter((m) => emails.includes(m.account)), refresh };
}
