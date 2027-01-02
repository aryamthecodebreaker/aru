import { Retry } from "../ui/Retry";
import { ArrowDownLeft, ArrowUpRight, ChevronLeft, ChevronRight, Eye, EyeOff, RefreshCw } from "../ui/icons";
import { memo, useCallback, useMemo, useRef, useState } from "react";
import { monthlyLine, subEvidence, subKey, subLine } from "../lib/subs";
import { api, errText, type Txn } from "../lib/api";
import { dayHeading, runs } from "../lib/daygroups";
import { money, monthYear, time } from "../lib/format";
import { useCached, useEvent, useNow, useSettings } from "../lib/hooks";
import { sameFields } from "../lib/same";
import { Notice, Seg, Spinner } from "../ui/controls";
import { Led } from "../ui/Led";
import { setupOpen } from "./EmailSetup";

const CATEGORIES = [
  "AI & software",
  "Apps & subscriptions",
  "Cloud & APIs",
  "Shopping",
  "Food",
  "Travel",
  "Bills",
  "Payments",
  "Transfers",
  "Business income",
  "Money received",
  "Cashback",
  "Refund",
  "Other",
];

function monthRange(offset: number) {
  const d = new Date();
  const from = new Date(d.getFullYear(), d.getMonth() + offset, 1);
  const to = new Date(d.getFullYear(), d.getMonth() + offset + 1, 1);
  return { from: from.getTime() / 1000, to: to.getTime() / 1000, label: monthYear(from) };
}

export function MoneyView() {
  const { s } = useSettings();
  const now = useNow(60_000);
  const [offset, setOffset] = useState(0);
  const r = monthRange(offset);
  const summary = useCached(`money:${r.from}`, () => api.moneySummary(r.from, r.to));
  const txns = useCached(`txns:${r.from}`, () => api.moneyList(r.from, r.to));
  const subs = useCached("subs", () => api.subs());
  const accounts = useCached("accounts", () => api.accounts());
  useEvent("accounts:changed", () => void accounts.reload());
  const reload = () => void Promise.all([summary.reload(), txns.reload(), subs.reload()]);
  useEvent("money:changed", reload);
  const [syncing, setSyncing] = useState(false);
  const [note, setNote] = useState<{ text: string; err?: boolean } | null>(null);
  const [filter, setFilter] = useState<"all" | "in" | "out">("all");
  const [showHidden, setShowHidden] = useState(false);

  const sync = async () => {
    setSyncing(true);
    setNote(null);
    try {
      const res = await api.moneySync();
      const added = res.reduce((n, x) => n + x.added, 0);
      const scanned = res.reduce((n, x) => n + x.scanned, 0);
      const more = res.some((x) => !x.complete) ? " More is left: Aru keeps going in the background, or sync again." : "";
      setNote({ text: (added ? `Found ${added} new ${added === 1 ? "transaction" : "transactions"} in ${scanned} emails.` : `Checked ${scanned} emails. Nothing new.`) + more });
      reload();
    } catch (e) {
      setNote({ text: errText(e), err: true });
    } finally {
      setSyncing(false);
    }
  };

  /** Shown at once, saved behind it; a save that fails is put back. */
  const save = async (t: Txn, change: Change) => {
    const next = { ...t, ...change };
    txns.set((txns.data ?? []).map((x) => (x.id === t.id ? next : x)));
    try {
      await api.moneyOverride(t.id, next.category, next.direction, next.hidden);
    } catch (e) {
      setNote({ text: `Couldn't save that change. ${errText(e)}`, err: true });
    }
    reload();
  };
  // One function for every row, for good: a new one each time would redraw them all.
  const latestSave = useRef(save);
  latestSave.current = save;
  const onSave = useCallback((t: Txn, change: Change) => void latestSave.current(t, change), []);

  const list = useMemo(() => (txns.data ?? []).filter((t) => (filter === "all" || t.direction === filter) && (showHidden || !t.hidden)), [txns.data, filter, showHidden]);
  const days = useMemo(() => runs(list, (t) => dayHeading(t.date * 1000, now)), [list, now]);

  if (accounts.data?.length === 0)
    return (
      <div className="empty">
        <h3>Money comes from your inbox</h3>
        <p>Aru reads bank alerts, UPI receipts and invoices in your main inbox and turns them into a ledger. Nothing is sent anywhere.</p>
        <button className="btn primary" onClick={() => setupOpen.set(true)}>
          Connect email
        </button>
      </div>
    );

  // Same choice the sync makes: the chosen account if it still exists, else the default one.
  const accts = accounts.data ?? [];
  const source = accts.find((a) => a.email === s["money.account"])?.email ?? accts.find((a) => a.calendar_default)?.email ?? accts[0]?.email ?? "";
  // Switching inboxes keeps what the earlier ones gave, and the figures count it.
  const also = accts.map((a) => a.email).filter((e) => e !== source && (s[`money.synced2.${e}`] || txns.data?.some((t) => t.account === e)));
  // Nothing to show is only true once the inbox has been read.
  const reading = !!source && !s[`money.synced2.${source}`];
  const totals = summary.data?.totals ?? [];
  const inr = totals.find((t) => t.currency === "INR") ?? totals[0];
  const outCats = (summary.data?.categories ?? []).filter((c) => c.direction === "out" && c.currency === (inr?.currency ?? "INR")).sort((a, b) => b.amount_minor - a.amount_minor);
  const spent = outCats.reduce((n, c) => n + c.amount_minor, 0);
  const maxCat = Math.max(1, ...outCats.map((c) => c.amount_minor));
  const upcoming = (subs.data ?? []).filter((x) => x.next_renewal * 1000 > now - 86_400_000).sort((a, b) => a.next_renewal - b.next_renewal);

  const repeats = monthlyLine(upcoming);
  // Grey dashes until the month is read: a zero would be a wrong answer.
  const figure = (minor: number, sign = false) => ({
    text: summary.data && !(reading && !totals.length) ? money(minor, inr?.currency ?? "INR", { sign }) : "--",
    color: summary.data && !(reading && !totals.length) ? undefined : "var(--ink-3)",
  });

  return (
    <div className="money">
      <header className="view-head">
        <h1>Money</h1>
        <div className="row">
          <button className="btn sm" onClick={() => setOffset(0)} disabled={offset === 0}>
            This month
          </button>
          <button className="icon-btn" aria-label="Previous month" title="Previous month" onClick={() => setOffset((o) => o - 1)}>
            <ChevronLeft />
          </button>
          <span className="cal-range">{r.label}</span>
          <button className="icon-btn" aria-label="Next month" title="Next month" onClick={() => setOffset((o) => o + 1)} disabled={offset >= 0}>
            <ChevronRight />
          </button>
        </div>
        <span className="grow" />
        <span className="faint truncate">From {source}</span>
        <button className="btn" onClick={() => void sync()} disabled={syncing}>
          {syncing ? <Spinner /> : <RefreshCw />} Check inbox now
        </button>
      </header>
      <Retry label="money data" sources={[accounts, summary, txns, subs]} />
      {also.length > 0 && <p className="faint money-also">Also counts what Aru read from {also.join(" and ")} before. New entries come only from {source}.</p>}
      {note && <Notice info={!note.err}>{note.text}</Notice>}

      <div className="money-top">
        <div className="figure">
          <span className="sec-h">In</span>
          <Led className="figure-n" {...figure(inr?.income_minor ?? 0)} dot={4} fit />
        </div>
        <div className="figure">
          <span className="sec-h">Out</span>
          <Led className="figure-n" {...figure(inr?.spent_minor ?? 0)} dot={4} fit />
        </div>
        <div className="figure">
          <span className="sec-h">Net</span>
          <Led className="figure-n" {...figure((inr?.income_minor ?? 0) - (inr?.spent_minor ?? 0), true)} dot={4} fit />
        </div>
        {totals
          .filter((t) => t !== inr)
          .map((t) => (
            <div key={t.currency} className="figure small">
              <span className="sec-h">{t.currency}</span>
              <span className="num">
                {[t.income_minor && `+${money(t.income_minor, t.currency)}`, t.spent_minor && `−${money(t.spent_minor, t.currency)}`].filter(Boolean).join(" · ") || money(0, t.currency)}
              </span>
            </div>
          ))}
      </div>

      <div className="money-grid">
        <section className="money-txns" aria-label="Transactions">
          <div className="row section-head">
            <h2 className="sec-h grow">Transactions</h2>
            <Seg label="Show" value={filter} onChange={setFilter} options={[{ value: "all", label: "All" }, { value: "in", label: "In" }, { value: "out", label: "Out" }]} />
            <button className={`icon-btn ${showHidden ? "on" : ""}`} aria-pressed={showHidden} aria-label="Show hidden transactions" title="Show hidden" onClick={() => setShowHidden((h) => !h)}>
              {showHidden ? <Eye /> : <EyeOff />}
            </button>
          </div>
          {txns.loading && !txns.data && <Spinner />}
          {txns.data && list.length === 0 && <p className="muted pad">{reading ? "Reading a year of receipts and bank alerts in your inbox. The first time can take a minute." : txns.data.length ? `No ${filter === "all" ? "visible" : filter === "in" ? "money in" : "money out"} transactions in ${r.label}.` : `No transactions found for ${r.label}. Aru checks your inbox every 20 minutes.`}</p>}
          <table className="txn-table">
            {/* Column widths live here: the first row is a day heading across all five. */}
            <colgroup>
              <col className="t-dir" />
              <col />
              <col className="t-cat" />
              <col className="t-amt" />
              <col className="t-act" />
            </colgroup>
            {days.map((g) => (
              <tbody key={g.items[0].id}>
                <tr className="txn-day">
                  <th colSpan={5} scope="rowgroup">
                    {g.heading}
                  </th>
                </tr>
                {g.items.map((t) => (
                  <TxnRow key={t.id} t={t} now={now} onSave={onSave} />
                ))}
              </tbody>
            ))}
          </table>
        </section>

        <aside className="money-side">
          <section>
            <h2 className="sec-h">Where it went</h2>
            {summary.data && outCats.length === 0 && <p className="muted">Nothing spent yet.</p>}
            <ul className="list cats">
              {outCats.map((c) => (
                <li key={c.category}>
                  <div className="row">
                    <span className="grow truncate">{c.category}</span>
                    <span className="faint num">{Math.round((c.amount_minor / spent) * 100)}%</span>
                    <span className="num cat-n">{money(c.amount_minor, c.currency)}</span>
                  </div>
                  <span className="cat-bar">
                    <i style={{ width: `${(c.amount_minor / maxCat) * 100}%` }} />
                  </span>
                </li>
              ))}
            </ul>
          </section>
          <section>
            <h2 className="sec-h">Subscriptions</h2>
            {repeats && <p className="faint num">{repeats}</p>}
            {subs.data && !subs.error && upcoming.length === 0 && <p className="muted">No repeating charges spotted yet.</p>}
            <ul className="list subs">
              {upcoming.map((x) => (
                <li key={subKey(x)} title={subEvidence(x)}>
                  <div className="grow">
                    <div className="truncate">
                      {x.name} {x.ai && <span className="tag">AI</span>}
                    </div>
                    <div className="faint">{subLine(x, now)}</div>
                  </div>
                  <span className="num">{money(x.amount_minor, x.currency)}</span>
                </li>
              ))}
            </ul>
          </section>
        </aside>
      </div>
    </div>
  );
}

type Change = Partial<Pick<Txn, "category" | "direction" | "hidden">>;
/** `now` isn't shown: the clock's tick redraws the times, should the time zone have changed. */
type RowProps = { t: Txn; now: number; onSave: (t: Txn, change: Change) => void };

/** Drawn again only when it would say something else: a change to one transaction leaves the others alone. */
const TxnRow = memo(function TxnRow({ t, onSave }: RowProps) {
  const who = t.counterparty || "Unknown";
  const cats = CATEGORIES.includes(t.category) ? CATEGORIES : [t.category, ...CATEGORIES];
  return (
    <tr className={t.hidden ? "hidden-row" : ""}>
      <td className="t-dir">{t.direction === "in" ? <ArrowDownLeft aria-label="In" /> : <ArrowUpRight className="faint" aria-label="Out" />}</td>
      <td className="t-who">
        <div className="truncate">{who}</div>
        <div className="faint truncate" title={t.subject}>
          {time(t.date * 1000)} · {t.source}
          {t.subject && t.subject !== t.counterparty && ` · ${t.subject}`}
        </div>
      </td>
      <td className="t-cat">
        <select className="field" value={t.category} onChange={(e) => onSave(t, { category: e.target.value })} aria-label={`Category for ${who}`}>
          {cats.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
      </td>
      <td className={`t-amt num ${t.direction === "in" ? "" : "muted"}`}>{money(t.direction === "in" ? t.amount_minor : -t.amount_minor, t.currency, { sign: true })}</td>
      <td className="t-act">
        <button className="icon-btn" title={t.direction === "in" ? "Mark as money out" : "Mark as money in"} aria-label={`Mark ${who} as money ${t.direction === "in" ? "out" : "in"}`} onClick={() => onSave(t, { direction: t.direction === "in" ? "out" : "in" })}>
          {t.direction === "in" ? <ArrowUpRight /> : <ArrowDownLeft />}
        </button>
        <button className="icon-btn" title={t.hidden ? "Count it again" : "Don't count this"} aria-label={t.hidden ? `Count ${who} again` : `Don't count ${who}`} onClick={() => onSave(t, { hidden: !t.hidden })}>
          {t.hidden ? <Eye /> : <EyeOff />}
        </button>
      </td>
    </tr>
  );
}, (a, b) => a.now === b.now && a.onSave === b.onSave && sameFields(a.t, b.t));
