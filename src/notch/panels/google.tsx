import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowDownLeft, ArrowUpRight, Video } from "../../ui/icons";
import { useEffect, useState } from "react";
import { api, MY_EVENTS, type Account, type CalEvent, type CalStatus } from "../../lib/api";
import { addDays, dayMonth, hoursMinutes, money, moneyShort, relative, startOfDay, time, weekdayLong } from "../../lib/format";
import { useAsync, useEvent, useNow } from "../../lib/hooks";
import { GoogleG } from "../../ui/GoogleG";
import { Led } from "../../ui/Led";
import { CopyLink, Linked } from "../../ui/links";
import { meetingUrl } from "../../lib/links";
import { useNotch } from "../data";
import { LATEST_MAX } from "../latestmail";
import { useSignInAgain } from "../../lib/signin";
import { friendlySyncError, apisOff, missingPermission, needsSignIn } from "../../lib/syncerror";
import { THIS_COMPUTER } from "../../lib/platform";
import { mailCopy } from "../../lib/mailsummary";

function NotConnected({ what }: { what: string }) {
  return (
    <div className="empty">
      <h3>Connect your Gmail</h3>
      <p>
        {what} It all stays on {THIS_COMPUTER}.
      </p>
      <div className="row">
        <button className="btn primary" onClick={() => void api.openMain("setup:google")}>
          <GoogleG /> Sign in with Google
        </button>
        <button className="btn" onClick={() => void api.openMain("setup")}>
          Other email
        </button>
      </div>
    </div>
  );
}

// --------------------------------------------------------------------- mail

export function MailPanel() {
  const { accounts, unread, mail, latestMail } = useNotch();
  const total = mail.total;
  const copy = mailCopy(mail, time);
  // The list is already loaded (latestmail.ts); opening the panel only checks
  // for anything newer behind it.
  const { refresh, failed } = latestMail;
  useEffect(() => refresh(), [refresh]);
  if (!accounts.length) return <NotConnected what="See your newest unread mail here, from Gmail, iCloud, Yahoo and most other mail." />;
  const colors = Object.fromEntries(accounts.map((a) => [a.email, a.color]));
  const msgs = (latestMail.messages ?? []).slice(0, LATEST_MAX);
  return (
    <div className="mailp">
      <div className="mailp-total">
        {/* The number alone: "211 UNREAD" is too wide for the column and crawled. */}
        {copy.led != null && <Led text={copy.led} dot={total ? 5 : 4} label={copy.label} fit />}
        <p className="muted">{mail.state === "ok" ? (total ? "unread in Primary, across all accounts" : copy.line) : copy.line}</p>
        <button className="btn" onClick={() => void api.openMain("inbox:all")}>
          Open all inboxes
        </button>
        <ul className="list mailp-accounts">
          {accounts.map((a) => (
            <AccountRow key={a.email} account={a} error={unread.find((x) => x.account === a.email)?.error} primary={unread.find((x) => x.account === a.email)?.primary} />
          ))}
        </ul>
      </div>
      <ul className="list mailp-msgs" aria-label="Newest unread mail">
        {failed && <li role="alert">Some messages couldn’t load. <button className="btn sm" disabled={latestMail.loading} onClick={() => refresh(true)}>Retry</button></li>}
        {msgs.map((m) => (
          <li key={`${m.account}/${m.id}`}>
            <button className="mailp-row" onClick={() => void api.openMain(`inbox:${m.account}#${m.id}`)} title="Open this email">
              <span className="acct-dot" style={{ background: colors[m.account] ?? "var(--ink-3)" }} aria-hidden />
              <span className="grow mailp-text">
                <span className="mailp-line">
                  <b className="truncate">{m.from_name || m.from}</b>
                  <span className="faint num">{relative(m.date)}</span>
                </span>
                <span className="truncate">
                  {m.subject || "(no subject)"}
                  {m.snippet && <span className="faint"> · {m.snippet}</span>}
                </span>
              </span>
            </button>
          </li>
        ))}
        {!msgs.length && !failed && (
          <li className="empty faint">{(latestMail.loading && !latestMail.messages) || mail.state === "checking"
              ? "Loading your mail…"
              : mail.state === "unavailable"
                ? whyNoMail(accounts, unread)
                : total
                  ? "Couldn't load the messages. Open your inbox to see them."
                  : "Nothing unread. Nice."}</li>
        )}
      </ul>
    </div>
  );
}

/** Why no account could be checked: the reason itself when they all share
 *  one, else a pointer to the account rows, which each have their own. */
export function whyNoMail(accounts: Pick<Account, "email" | "needs_auth">[], unread: { account: string; error?: string | null }[]): string {
  const reasons = new Set(accounts.map((a) => {
    const error = unread.find((u) => u.account === a.email)?.error;
    return error ? friendlySyncError(error) : a.needs_auth ? SIGNED_OUT : "";
  }));
  const [only] = reasons;
  return reasons.size === 1 && only ? only : "Mail couldn't be checked. Click an account on the left to fix it.";
}

const SIGNED_OUT = "Google signed Aru out of this account. Sign in again to keep it syncing.";

/** Signing in again fixes a Google account that can't sync (expired sign-in,
 *  a permission left unticked), unless the problem is only the network. */
export function rowAction(a: Pick<Account, "kind" | "needs_auth">, error: string | null | undefined): "signin" | "enable" | "settings" | "inbox" {
  if (a.kind === "google" && !a.needs_auth && apisOff(error)) return "enable";
  if (a.needs_auth || needsSignIn(error)) return a.kind === "google" ? "signin" : "settings";
  if (!error || /^offline:/i.test(error.trim())) return "inbox";
  return a.kind === "google" ? "signin" : "settings";
}

/** One account on the Mail panel. A row that can't sync starts the fix when
 *  clicked (Google sign-in, or Settings for an app password) instead of
 *  opening an inbox that has nothing new to show. */
function AccountRow({ account: a, error, primary }: { account: Account; error?: string | null; primary?: number }) {
  const [state, setState] = useState<"idle" | "done" | "error">("idle");
  const [why, setWhy] = useState<string>();
  const signIn = useSignInAgain(
    () => setState("done"),
    (e) => {
      setWhy(e ?? undefined);
      setState(e ? "error" : "idle");
    },
  );
  // A later failure is a new problem: don't keep showing the earlier "Signed in".
  useEffect(() => {
    setState((current) => (current === "done" || current === "error" ? "idle" : current));
    setWhy(undefined);
  }, [a.needs_auth, error]);
  const action = rowAction(a, error);
  const reason = error ? friendlySyncError(error) : a.needs_auth ? SIGNED_OUT : undefined;
  const label =
    signIn.waiting ? "Open Google again"
    : state === "done" ? "Signed in"
    : state === "error" ? "Try again"
    : action === "enable" ? "Turn on Gmail"
    : missingPermission(error) ? "Tick every box"
    : a.needs_auth || needsSignIn(error) ? "Sign in again"
    : error ? (action === "signin" ? "Can't sync · Sign in again" : "Can't sync")
    : null;
  const onClick = () => {
    if (action === "inbox") return void api.openMain(`inbox:${a.email}`);
    if (action === "enable") return void api.googleApisOff(a.email).then((url) => (url ? openUrl(url) : undefined)).catch(() => undefined);
    if (action === "settings") return void api.openMain("settings");
    signIn.start(a.email);
  };
  return (
    <li>
      <button className="mailp-acct" onClick={onClick} title={state === "error" ? why : reason ? `${a.email}\n${reason}` : a.email}>
        <span className="acct-dot" style={{ background: a.color }} aria-hidden />
        <span className="grow truncate">{a.email}</span>
        {label ? (
          <span className={state === "done" ? "faint" : action === "inbox" ? "faint" : "err"}>{label}</span>
        ) : (
          <span className="num mailp-n">{primary ?? "–"}</span>
        )}
      </button>
    </li>
  );
}

// ----------------------------------------------------------------- calendar

export function groupByDay(events: CalEvent[], today = startOfDay(Date.now())) {
  const days = new Map<number, CalEvent[]>();
  for (const e of events) {
    const k = Math.max(startOfDay(e.start * 1000), today);
    days.set(k, [...(days.get(k) ?? []), e]);
  }
  return [...days.entries()].sort((a, b) => a[0] - b[0]);
}

export const needsAttention = (n: number) => `${n} calendar${n > 1 ? "s need" : " needs"} attention`;

/** Which visible calendars didn't answer the last refresh. Hidden ones
 *  never show here: they're absent by choice. */
function CalAttention({ status }: { status: CalStatus | null }) {
  if (!status?.attention.length) return null;
  return (
    <div className="calp-attn" role="status">
      <strong>{needsAttention(status.attention.length)}</strong>
      {status.attention.map((p) => (
        <span key={p.account} className="calp-attn-row">
          <span className="faint truncate">
            {p.account === MY_EVENTS ? "My events" : p.account}
            {" · "}
            {missingPermission(p.detail) ? "needs a permission, sign in again" : p.reason === "sign_in" || needsSignIn(p.detail) ? "Google signed you out" : p.last_known ? "couldn't refresh, showing last known events" : "couldn't refresh"}
          </span>
          {(p.reason === "sign_in" || needsSignIn(p.detail)) && p.account.includes("@") && <Reconnect account={p.account} detail={p.detail} />}
        </span>
      ))}
    </div>
  );
}

/** One click back in: opens Google's page, you press Allow, done. */
function Reconnect({ account, detail }: { account: string; detail?: string }) {
  const [state, setState] = useState<"idle" | "done" | "error">("idle");
  const [why, setWhy] = useState<string>();
  const signIn = useSignInAgain(
    () => setState("done"),
    (e) => {
      setWhy(e ?? undefined);
      setState(e ? "error" : "idle");
    },
  );
  // The calendar reported a new failure after the last sign-in: offer the fix again.
  useEffect(() => {
    setState((current) => (current === "done" || current === "error" ? "idle" : current));
    setWhy(undefined);
  }, [detail]);
  if (state === "done") return <span className="faint">Signed in. Loading your events…</span>;
  return (
    <button
      className="btn sm primary"
      title={state === "error" ? why : undefined}
      onClick={() => {
        signIn.start(account);
      }}
    >
      {signIn.waiting ? "Open Google again" : state === "error" ? "Try again" : "Sign in again"}
    </button>
  );
}

export function CalendarPanel() {
  const { accounts, events, calStatus } = useNotch();
  const [joinError, setJoinError] = useState(false);
  const now = useNow(30_000);
  // My events work without any account, so only an empty calendar asks for one.
  if (!accounts.length && !events.length)
    return (
      <div className="empty">
        <h3>Nothing planned</h3>
        <p>Add your own events, which need no account, or bring in your Google or iCloud calendar.</p>
        <div className="row">
          <button className="btn primary" onClick={() => void api.openMain("calendar:new")}>
            New event
          </button>
          <button className="btn" onClick={() => void api.openMain("calendar:connect")}>
            Connect calendar
          </button>
        </div>
      </div>
    );
  const upcoming = events.filter((e) => e.end * 1000 > now).sort((a, b) => a.start - b.start);
  // Nothing can be said about the week before the calendars have answered once.
  if (!upcoming.length && !calStatus) return <p className="empty faint">Loading your calendar…</p>;
  if (!upcoming.length) {
    // "Clear" only when every calendar you show actually answered.
    const partial = !!calStatus?.attention.length;
    return (
      <div className="empty">
        <h3>{partial ? "Nothing on the calendars that loaded" : "A clear week"}</h3>
        {partial ? <CalAttention status={calStatus} /> : <p>No events in the next 7 days on the calendars you show.</p>}
        <button className="btn" onClick={() => void api.openMain("calendar")}>Open calendar</button>
      </div>
    );
  }
  const today = startOfDay(now);
  return (
    <div className="calp">
      <CalAttention status={calStatus} />
      {joinError && <p role="alert">Couldn’t open the meeting. Copy its link and open it in your browser.</p>}
      {groupByDay(upcoming, today).map(([day, list]) => (
        <section key={day} className="calp-day">
          <h2 className="calp-date">
            {day === today ? "Today" : day === addDays(today, 1) ? "Tomorrow" : weekdayLong(day)}
            <span className="faint"> {dayMonth(day, now)}</span>
          </h2>
          <ul className="list">
            {list.map((e) => {
              const live = e.start * 1000 <= now && e.end * 1000 > now;
              const join = meetingUrl(e);
              return (
                <li key={e.account + e.id} className={`calp-ev ${live ? "live" : ""}`}>
                  <span className="calp-bar" style={{ background: e.color }} aria-hidden />
                  <span className="calp-time num">{e.all_day ? "All day" : time(e.start * 1000)}</span>
                  <span className="calp-len num faint">{!e.all_day && e.end > e.start && hoursMinutes(Math.round((e.end - e.start) / 60))}</span>
                  <span className="grow truncate" title={[e.title, e.location].filter(Boolean).join(" · ")}>
                    <Linked text={e.title} />
                    {e.shared && e.calendar && <span className="faint"> · {e.calendar}</span>}
                    {/* A location that's only the meeting link repeats the Join button. */}
                    {e.location && !(join && e.location.trim() === join) && (
                      <span className="faint">
                        {" · "}
                        <Linked text={e.location} />
                      </span>
                    )}
                  </span>
                  {live ? <span className="live-tag">Now</span> : !e.all_day && day === today && <span className="faint">{relative(e.start * 1000, now)}</span>}
                  {join && (
                    <>
                      <CopyLink url={join} label="Copy meeting link" />
                      <button className="btn sm" title={join} aria-label={`Join ${e.title}`} onClick={() => { setJoinError(false); void openUrl(join).catch(() => setJoinError(true)); }}>
                        <Video /> Join
                      </button>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

// -------------------------------------------------------------------- money

export function MoneyPanel() {
  const { accounts } = useNotch();
  const now = useNow(60_000);
  const from = new Date(new Date(now).getFullYear(), new Date(now).getMonth(), 1).getTime() / 1000;
  const to = Math.floor(now / 1000) + 86_400;
  const sum = useAsync(() => api.moneySummary(from, to), [from]);
  const recent = useAsync(() => api.moneyRecent(12), []);
  const subs = useAsync(() => api.subs(), []);
  useEvent("money:changed", () => {
    void sum.reload();
    void recent.reload();
    void subs.reload();
  });
  if (!accounts.length) return <NotConnected what="See money in and out here, read from the receipts and bank alerts in your inbox." />;
  // Rupees first (the receipt readers are Indian banks), else whatever there is.
  const totals = sum.data?.totals ?? [];
  const inr = totals.find((t) => t.currency === "INR") ?? totals[0];
  const cur = inr?.currency ?? "INR";
  const others = totals.filter((t) => t.currency !== cur);
  const renewals = (subs.data ?? []).filter((x) => x.next_renewal * 1000 > now).sort((a, b) => a.next_renewal - b.next_renewal).slice(0, 3);

  return (
    <div className="moneyp">
      {(sum.error || recent.error || subs.error) && (
        <p role="alert">Some receipt data couldn’t load. <button className="btn sm" onClick={() => {
          void sum.reload();
          void recent.reload();
          void subs.reload();
        }}>Retry</button></p>
      )}
      <div className="moneyp-totals">
        <div>
          <h2 className="bay-h">In this month</h2>
          <Led text={sum.data ? moneyShort(inr?.income_minor ?? 0, cur) : "--"} dot={4.5} fit />
        </div>
        <div>
          <h2 className="bay-h">Spent this month</h2>
          <Led text={sum.data ? moneyShort(inr?.spent_minor ?? 0, cur) : "--"} dot={4.5} fit />
        </div>
        {others.map((t) => (
          <p key={t.currency} className="faint">
            Also {money(t.income_minor, t.currency)} in · {money(t.spent_minor, t.currency)} out
          </p>
        ))}
        {renewals.length > 0 && (
          <div>
            <h2 className="bay-h">Renewing soon</h2>
            <ul className="list">
              {renewals.map((r) => (
                <li key={r.name} className="moneyp-sub" title={r.name}>
                  <span className="truncate">{r.name}</span>
                  <span className="num">{money(r.amount_minor, r.currency)}</span>
                  <span className="faint">{relative(r.next_renewal * 1000, now)}</span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
      <div className="moneyp-list">
        <div className="row">
          <h2 className="bay-h grow">Latest</h2>
          <button className="btn sm" onClick={() => void api.openMain("money")}>Open money</button>
        </div>
        {recent.data?.length === 0 && <p className="muted">No receipts found yet. Aru reads them from your main inbox every 20 minutes.</p>}
        <ul className="list">
          {(recent.data ?? []).filter((t) => !t.hidden).slice(0, 8).map((t) => (
            <li key={t.id} className="txn">
              {t.direction === "in" ? <ArrowDownLeft width={15} /> : <ArrowUpRight className="faint" width={15} />}
              <span className="grow truncate">{t.counterparty}</span>
              <span className="faint">{relative(t.date * 1000, now)}</span>
              <span className={`num ${t.direction === "in" ? "" : "muted"}`}>{money(t.direction === "in" ? t.amount_minor : -t.amount_minor, t.currency, { sign: true })}</span>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
