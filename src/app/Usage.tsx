import { RefreshCw } from "lucide-react";
import { AiUsage } from "../notch/panels/ai";
import { api } from "../lib/api";
import { money, relative } from "../lib/format";
import { useAsync, useNow, usePoll } from "../lib/hooks";

export function UsageView() {
  const usage = usePoll(() => api.usage(), 60_000);
  const subs = useAsync(() => api.subs(), []);
  const now = useNow(60_000);
  const readAt = Math.max(usage.data?.claude?.read_at ?? 0, usage.data?.codex?.read_at ?? 0);
  const ai = (subs.data ?? []).filter((x) => x.ai);
  // Rough monthly cost: yearly plans divided by 12.
  const monthly = ai.reduce((n, x) => n + (x.currency === "INR" ? (x.period === "year" ? x.amount_minor / 12 : x.amount_minor) : 0), 0);

  return (
    <div className="usage">
      <header className="view-head">
        <h1>AI usage</h1>
        <span className="grow" />
        <span className="faint">{readAt > 0 ? `Read ${relative(readAt * 1000, now)}` : ""}</span>
        <button className="icon-btn" aria-label="Refresh" onClick={() => void usage.reload()}>
          <RefreshCw className={usage.loading ? "spin" : ""} />
        </button>
      </header>
      <div className="usage-body">
        <AiUsage usage={usage.data} refreshUsage={() => void usage.reload()} />
      </div>
      <section className="usage-subs">
        <div className="row section-head">
          <h2 className="sec-h grow">AI subscriptions, from your receipts</h2>
          {monthly > 0 && <span className="num">about {money(monthly, "INR")} a month</span>}
        </div>
        {subs.data && ai.length === 0 && <p className="muted">No AI subscriptions found in your receipts yet.</p>}
        <ul className="list subs">
          {ai.map((x) => (
            <li key={x.name}>
              <div className="grow">
                <div className="truncate">{x.name}</div>
                <div className="faint">
                  {x.period === "year" ? "Yearly" : "Monthly"} · {x.charges} {x.charges === 1 ? "charge" : "charges"} · renews {relative(x.next_renewal * 1000, now)}
                </div>
              </div>
              <span className="num">{money(x.amount_minor, x.currency)}</span>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
