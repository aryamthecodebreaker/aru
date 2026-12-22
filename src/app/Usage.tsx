import { Retry } from "../ui/Retry";
import { RefreshCw } from "lucide-react";
import { useEffect } from "react";
import { AiUsage } from "../notch/panels/ai";
import { api } from "../lib/api";
import { monthlyLine, subEvidence, subKey, subLine } from "../lib/subs";
import { money } from "../lib/format";
import { useCached, useNow } from "../lib/hooks";
import { Spinner } from "../ui/controls";

export function UsageView() {
  const usage = useCached("usage", () => api.usage());
  const { reload } = usage;
  useEffect(() => {
    const id = window.setInterval(() => void reload(), 60_000);
    return () => window.clearInterval(id);
  }, [reload]);
  const subs = useCached("subs", () => api.subs());
  const now = useNow(60_000);
  const ai = (subs.data ?? []).filter((x) => x.ai);
  const monthly = monthlyLine(ai);

  return (
    <div className="usage">
      <header className="view-head">
        <h1>AI usage</h1>
        <span className="grow" />
        <button className="icon-btn" aria-label="Refresh" title="Refresh" disabled={usage.loading || subs.loading} onClick={() => { void usage.reload(); void subs.reload(); }}>
          <RefreshCw className={usage.loading || subs.loading ? "spin" : ""} />
        </button>
      </header>
      <div className="usage-body">
        <Retry label="usage or subscriptions" sources={[usage, subs]} />
        {/* Not before the first reading: it would offer to connect what's already connected. */}
        {usage.data || usage.error ? <AiUsage usage={usage.data} refreshUsage={() => void usage.reload()} /> : <Spinner />}
      </div>
      <section className="usage-subs">
        <div className="row section-head">
          <h2 className="sec-h grow">AI subscriptions, from your receipts</h2>
          {monthly && <span className="num">{monthly}</span>}
        </div>
        {subs.data && ai.length === 0 && <p className="muted">No AI subscriptions found in your receipts yet.</p>}
        <ul className="list subs">
          {ai.map((x) => (
            <li key={subKey(x)} title={subEvidence(x)}>
              <div className="grow">
                <div className="truncate">{x.name}</div>
                <div className="faint">{subLine(x, now)}</div>
              </div>
              <span className="num">{money(x.amount_minor, x.currency)}</span>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
