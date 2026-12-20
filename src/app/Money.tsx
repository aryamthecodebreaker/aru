import { Retry } from "../ui/Retry";
import { ArrowDownLeft, ArrowUpRight, ChevronLeft, ChevronRight, Eye, EyeOff, RefreshCw } from "lucide-react";
import { useState } from "react";
import { subEvidence, subKey, subLine } from "../lib/subs";
import { api, errText, type Txn } from "../lib/api";
import { money, monthYear, relative } from "../lib/format";
import { useAsync, useEvent, useNow, useSettings } from "../lib/hooks";
import { Notice, Seg, Spinner } from "../ui/controls";
import { Led } from "../ui/Led";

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

export function MoneyView({ goSettings }: { goSettings: () => void }) {
  const { s } = useSettings();
  const now = useNow(60_000);
  const [offset, setOffset] = useState(0);
  const r = monthRange(offset);
  const summary = useAsync(() => api.moneySummary(r.from, r.to), [r.from]);
  const txns = useAsync(() => api.moneyList(r.from, r.to), [r.from]);
  const subs = useAsync(() => api.subs(), []);
  const accounts = useAsync(() => api.accounts(), []);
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

  if (accounts.data?.length === 0)
    return (
      <div className="empty">
        <h3>Money comes from your inbox</h3>
        <p>Aru reads bank alerts, UPI receipts and invoices in your main inbox and turns them into a ledger. Nothing is sent anywhere.</p>
        <button className="btn primary" onClick={goSettings}>
          Add your email in Settings
        </button>
      </div>
    );

  // Same choice the sync makes: the chosen account if it still exists, else the default one.
  const accts = accounts.data ?? [];
  const source = accts.find((a) => a.email === s["money.account"])?.email ?? accts.find((a) => a.calendar_default)?.email ?? accts[0]?.email ?? "";
  const totals = summary.data?.totals ?? [];
  const inr = totals.find((t) => t.currency === "INR") ?? totals[0];
  const outCats = (summary.data?.categories ?? []).filter((c) => c.direction === "out" && c.currency === (inr?.currency ?? "INR")).sort((a, b) => b.amount_minor - a.amount_minor);
  const maxCat = Math.max(1, ...outCats.map((c) => c.amount_minor));
  const list = (txns.data ?? []).filter((t) => (filter === "all" || t.direction === filter) && (showHidden || !t.hidden));
  const upcoming = (subs.data ?? []).filter((x) => x.next_renewal * 1000 > now - 86_400_000).sort((a, b) => a.next_renewal - b.next_renewal);

  return (
    <div className="money">
      <header className="view-head">
        <h1>Money</h1>
        <div className="row">
          <button className="icon-btn" aria-label="Previous month" onClick={() => setOffset((o) => o - 1)}>
            <ChevronLeft />
          </button>
          <span className="cal-range">{r.label}</span>
          <button className="icon-btn" aria-label="Next month" onClick={() => setOffset((o) => o + 1)} disabled={offset >= 0}>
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
      {note && <Notice info={!note.err}>{note.text}</Notice>}

      <div className="money-top">
        <div className="figure">
          <span className="sec-h">In</span>
          <Led className="figure-n" text={money(inr?.income_minor ?? 0, inr?.currency ?? "INR")} dot={4} fit />
        </div>
        <div className="figure">
          <span className="sec-h">Out</span>
          <Led className="figure-n" text={money(inr?.spent_minor ?? 0, inr?.currency ?? "INR")} dot={4} fit />
        </div>
        <div className="figure">
          <span className="sec-h">Net</span>
          <Led className="figure-n" text={money((inr?.income_minor ?? 0) - (inr?.spent_minor ?? 0), inr?.currency ?? "INR", { sign: true })} dot={4} fit />
        </div>
        {totals
          .filter((t) => t !== inr)
          .map((t) => (
            <div key={t.currency} className="figure small">
              <span className="sec-h">{t.currency}</span>
              <span className="num">
                +{money(t.income_minor, t.currency)} · −{money(t.spent_minor, t.currency)}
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
          {txns.data && list.length === 0 && <p className="muted pad">No transactions found for {r.label}. Aru checks your inbox every 20 minutes.</p>}
          <table className="txn-table">
            <tbody>
              {list.map((t) => (
                <TxnRow key={t.id} t={t} now={now} onChange={reload} />
              ))}
            </tbody>
          </table>
        </section>

        <aside className="money-side">
          <section>
            <h2 className="sec-h">Where it went</h2>
            {outCats.length === 0 && <p className="muted">Nothing spent yet.</p>}
            <ul className="list cats">
              {outCats.map((c) => (
                <li key={c.category}>
                  <div className="row">
                    <span className="grow truncate">{c.category}</span>
                    <span className="num">{money(c.amount_minor, c.currency)}</span>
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

function TxnRow({ t, now, onChange }: { t: Txn; now: number; onChange: () => void }) {
  const save = (category: string, direction: string, hidden: boolean) => void api.moneyOverride(t.id, category, direction, hidden).then(onChange);
  const cats = CATEGORIES.includes(t.category) ? CATEGORIES : [t.category, ...CATEGORIES];
  return (
    <tr className={t.hidden ? "hidden-row" : ""}>
      <td className="t-dir">{t.direction === "in" ? <ArrowDownLeft aria-label="In" /> : <ArrowUpRight className="faint" aria-label="Out" />}</td>
      <td className="t-who">
        <div className="truncate">{t.counterparty || "Unknown"}</div>
        <div className="faint truncate" title={t.subject}>
          {t.source} · {relative(t.date * 1000, now)}
        </div>
      </td>
      <td className="t-cat">
        <select className="field" value={t.category} onChange={(e) => save(e.target.value, t.direction, t.hidden)} aria-label={`Category for ${t.counterparty}`}>
          {cats.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
      </td>
      <td className={`t-amt num ${t.direction === "in" ? "" : "muted"}`}>{money(t.direction === "in" ? t.amount_minor : -t.amount_minor, t.currency, { sign: true })}</td>
      <td className="t-act">
        <button className="icon-btn" title={t.direction === "in" ? "Mark as money out" : "Mark as money in"} aria-label="Flip direction" onClick={() => save(t.category, t.direction === "in" ? "out" : "in", t.hidden)}>
          {t.direction === "in" ? <ArrowUpRight /> : <ArrowDownLeft />}
        </button>
        <button className="icon-btn" title={t.hidden ? "Count it again" : "Don't count this"} aria-label={t.hidden ? "Unhide" : "Hide"} onClick={() => save(t.category, t.direction, !t.hidden)}>
          {t.hidden ? <Eye /> : <EyeOff />}
        </button>
      </td>
    </tr>
  );
}
