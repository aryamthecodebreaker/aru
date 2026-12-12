import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowDownLeft, ArrowUpRight, ExternalLink, Video } from "lucide-react";
import { api, type CalEvent } from "../../lib/api";
import { dayMonth, money, moneyShort, relative, startOfDay, time } from "../../lib/format";
import { useAsync, useEvent, useNow } from "../../lib/hooks";
import { Led } from "../../ui/Led";
import { CopyLink, Linked } from "../../ui/links";
import { meetingUrl } from "../../lib/links";
import { useNotch } from "../data";
import { friendlySyncError, needsSignIn } from "../../lib/syncerror";

function NotConnected({ what }: { what: string }) {
  return (
    <div className="empty">
      <h3>Add your email first</h3>
      <p>Add your email in Settings and {what} shows up here.</p>
      <button className="btn primary" onClick={() => void api.openMain("settings")}>
        Open settings
      </button>
    </div>
  );
}

// --------------------------------------------------------------------- mail

export function MailPanel() {
  const { accounts, unread } = useNotch();
  if (!accounts.length) return <NotConnected what="your unread mail" />;
  const total = unread.reduce((n, u) => n + (u.error ? 0 : u.primary), 0);
  return (
    <div className="mailp">
      <div className="mailp-total">
        <Led text={total ? `${total} UNREAD` : "ALL READ"} dot={5} />
        <p className="muted">in Primary, across all accounts</p>
        <button className="btn" onClick={() => void api.openMain("inbox:all")}>
          Open all inboxes
        </button>
      </div>
      <ul className="list mailp-accounts">
        {accounts.map((a) => {
          const u = unread.find((x) => x.account === a.email);
          return (
            <li key={a.email}>
              <button className="mailp-row" onClick={() => void api.openMain(`inbox:${a.email}`)}>
                <span className="acct-dot" style={{ background: a.color }} aria-hidden />
                <span className="grow truncate">{a.email}</span>
                {a.needs_auth || needsSignIn(u?.error) ? (
                  <span className="err">Sign in again</span>
                ) : u?.error ? (
                  <span className="faint" title={friendlySyncError(u.error)}>
                    Can't sync right now
                  </span>
                ) : (
                  <>
                    <span className="num mailp-count">{u?.primary ?? "–"}</span>
                    <span className="faint num">{u ? `${u.inbox} in inbox` : ""}</span>
                  </>
                )}
                <ExternalLink className="faint" width={14} />
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

// ----------------------------------------------------------------- calendar

function groupByDay(events: CalEvent[]) {
  const days = new Map<number, CalEvent[]>();
  for (const e of events) {
    const k = startOfDay(e.start * 1000);
    days.set(k, [...(days.get(k) ?? []), e]);
  }
  return [...days.entries()].sort((a, b) => a[0] - b[0]);
}

export function CalendarPanel() {
  const { accounts, events } = useNotch();
  const now = useNow(30_000);
  if (!accounts.length) return <NotConnected what="your next week of events" />;
  const upcoming = events.filter((e) => e.end * 1000 > now).sort((a, b) => a.start - b.start);
  if (!upcoming.length)
    return (
      <div className="empty">
        <h3>A clear week</h3>
        <p>No events in the next 7 days on the calendars you show.</p>
        <button className="btn" onClick={() => void api.openMain("calendar")}>Open calendar</button>
      </div>
    );
  const today = startOfDay(now);
  return (
    <div className="calp">
      {groupByDay(upcoming).map(([day, list]) => (
        <section key={day} className="calp-day">
          <h2 className="calp-date">
            {day === today ? "Today" : day === today + 86_400_000 ? "Tomorrow" : new Date(day).toLocaleDateString("en-GB", { weekday: "long" })}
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
                  <span className="grow truncate">
                    <Linked text={e.title} />
                    {e.location && (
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
                      <button className="btn sm" title={join} onClick={() => void openUrl(join)}>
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
  const recent = useAsync(() => api.moneyRecent(8), []);
  const subs = useAsync(() => api.subs(), []);
  useEvent("money:changed", () => {
    void sum.reload();
    void recent.reload();
    void subs.reload();
  });
  if (!accounts.length) return <NotConnected what="money in and out from your receipts" />;
  // Rupees first (the receipt readers are Indian banks), else whatever there is.
  const totals = sum.data?.totals ?? [];
  const inr = totals.find((t) => t.currency === "INR") ?? totals[0];
  const cur = inr?.currency ?? "INR";
  const others = totals.filter((t) => t.currency !== cur);
  const renewals = (subs.data ?? []).filter((x) => x.next_renewal * 1000 > now).sort((a, b) => a.next_renewal - b.next_renewal).slice(0, 3);

  return (
    <div className="moneyp">
      <div className="moneyp-totals">
        <div>
          <h2 className="bay-h">In this month</h2>
          <Led text={moneyShort(inr?.income_minor ?? 0, cur)} dot={4.5} />
        </div>
        <div>
          <h2 className="bay-h">Spent this month</h2>
          <Led text={moneyShort(inr?.spent_minor ?? 0, cur)} dot={4.5} />
        </div>
        {others.map((t) => (
          <p key={t.currency} className="faint">
            Also {money(t.income_minor, t.currency)} in · {money(t.spent_minor, t.currency)} out
          </p>
        ))}
        <button className="btn" onClick={() => void api.openMain("money")}>Open money</button>
      </div>
      <div className="moneyp-list">
        <h2 className="bay-h">Latest</h2>
        {recent.data?.length === 0 && <p className="muted">No receipts found yet. Aru reads them from your main inbox every 20 minutes.</p>}
        <ul className="list">
          {(recent.data ?? []).filter((t) => !t.hidden).slice(0, 6).map((t) => (
            <li key={t.id} className="txn">
              {t.direction === "in" ? <ArrowDownLeft width={15} /> : <ArrowUpRight className="faint" width={15} />}
              <span className="grow truncate">{t.counterparty}</span>
              <span className="faint">{relative(t.date * 1000, now)}</span>
              <span className={`num ${t.direction === "in" ? "" : "muted"}`}>{money(t.direction === "in" ? t.amount_minor : -t.amount_minor, t.currency, { sign: true })}</span>
            </li>
          ))}
        </ul>
        {renewals.length > 0 && (
          <>
            <h2 className="bay-h">Renewing soon</h2>
            <ul className="list">
              {renewals.map((r) => (
                <li key={r.name} className="txn">
                  <span className="grow truncate">{r.name}</span>
                  <span className="faint">{relative(r.next_renewal * 1000, now)}</span>
                  <span className="num">{money(r.amount_minor, r.currency)}</span>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </div>
  );
}
