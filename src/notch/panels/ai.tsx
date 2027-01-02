import { useState } from "react";
import { api, errText, type AgyTotals, type AntigravityUsage, type Limits, type T3Plan, type UsageSnapshot, type UsageWindow } from "../../lib/api";
import { count, dayMonth, duration, isoDay, plural, relative } from "../../lib/format";
import { useAsync, useNow } from "../../lib/hooks";
import { Meter } from "../../ui/controls";
import { Led } from "../../ui/Led";
import { THIS_COMPUTER } from "../../lib/platform";
import { useNotch } from "../data";

/** "Connect Claude Code", saying why when it can't (e.g. Claude Code was
 *  never run on this PC) instead of doing nothing. */
export function ConnectClaude({ onDone, primary }: { onDone: () => unknown; primary?: boolean }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  return (
    <>
      <button
        className={`btn ${primary ? "primary" : "sm"}`}
        disabled={busy}
        onClick={() => {
          setBusy(true);
          setErr(null);
          api
            .claudeConnect()
            .then(onDone)
            .catch((e) => setErr(errText(e)))
            .finally(() => setBusy(false));
        }}
      >
        Connect Claude Code
      </button>
      {err && (
        <p className="err" role="alert">
          {err}
        </p>
      )}
    </>
  );
}

function WindowRow({ name, w, now }: { name: string; w: UsageWindow | null | undefined; now: number }) {
  if (!w) return null;
  const left = w.resets_at ? w.resets_at * 1000 - now : null;
  return (
    <div className="lim-row">
      <span className="lim-name">{name}</span>
      <Meter value={w.reset_passed ? 0 : w.used_percent} label={`${name} used`} segments={24} />
      <Led className="lim-pct" text={w.reset_passed ? "--" : `${Math.round(w.used_percent)}%`} dot={2} color={w.reset_passed ? "var(--ink-3)" : undefined} fit />
      <span className="faint lim-reset">{w.reset_passed ? "Reset passed · waiting for a reading" : left != null && left > 0 ? `resets in ${duration(left / 1000)}` : ""}</span>
    </div>
  );
}

function LimitsBlock({ title, l, now, missing }: { title: string; l: Limits | null | undefined; now: number; missing: React.ReactNode }) {
  return (
    <div className="lim">
      <h2 className="bay-h">
        {title}
        {/* Each provider's own reading time: one can be hours older than the other. */}
        {l && <ReadAt at={l.read_at} now={now} />}
      </h2>
      {l ? (
        <>
          <WindowRow name="5 hours" w={l.five_hour} now={now} />
          <WindowRow name="Week" w={l.weekly} now={now} />
        </>
      ) : (
        missing
      )}
    </div>
  );
}

function ReadAt({ at, now }: { at: number; now: number }) {
  return <span className="faint lim-read"> · read {relative(at * 1000, now).replace(/^now$/, "just now")}</span>;
}

/** An agent whose limits only T3 Code reads. Its windows have its own names. */
function T3Block({ p, now }: { p: T3Plan; now: number }) {
  return (
    <div className="lim" title="From what T3 Code last read. Open T3 Code to refresh it.">
      <h2 className="bay-h">
        {p.name} · T3 Code
        <ReadAt at={p.read_at} now={now} />
      </h2>
      {p.windows.map((w, i) => (
        <WindowRow key={i} name={w.label} w={w} now={now} />
      ))}
    </div>
  );
}

function agyLine(t: AgyTotals) {
  if (!t.calls) return "nothing yet";
  return `${count(t.calls)} ${t.calls === 1 ? "call" : "calls"} · ${count(t.output)} out · ${count(t.input)} read · ${count(t.conversations)} ${t.conversations === 1 ? "chat" : "chats"}`;
}

/** Antigravity keeps its quota online only, so this is activity (model
 *  calls and tokens from its conversation files), never a guessed "% left". */
function AntigravityBlock({ a, now }: { a: AntigravityUsage; now: number }) {
  return (
    <div className="lim agy" title="From Antigravity's own files on this PC. Antigravity doesn't save its quota, so Aru shows activity, not what's left.">
      <h2 className="bay-h">
        Antigravity
        {a.last_used && <span className="faint lim-read"> · used {relative(a.last_used * 1000, now).replace(/^now$/, "just now")}</span>}
      </h2>
      <div className="agy-row">
        <span className="lim-name">Today</span>
        <span className="num">{agyLine(a.today)}</span>
      </div>
      <div className="agy-row">
        <span className="lim-name">7 days</span>
        <span className="num">{agyLine(a.week)}</span>
      </div>
    </div>
  );
}

export function AiPanel() {
  const { usage, refreshUsage } = useNotch();
  return <AiUsage usage={usage} refreshUsage={refreshUsage} />;
}

/** Claude and Codex limits, Antigravity activity, then Claude Code activity from its own logs.
 *  Shared by the notch panel and the main window's AI usage view. */
export function AiUsage({ usage, refreshUsage }: { usage: UsageSnapshot | null | undefined; refreshUsage: () => unknown }) {
  const now = useNow(30_000);
  const st = useAsync(() => api.claudeStats(), [usage]);
  const s = st.data;
  // 16 weeks of days, as columns of 7 (Monday at top).
  const days = s?.days ?? [];
  const max = Math.max(1, ...days.map((d) => d.messages));
  const firstDow = days.length ? (new Date(days[0].day + "T00:00").getDay() + 6) % 7 : 0;
  const cells = [...Array(firstDow).fill(null), ...days];
  const today = isoDay(now);
  // Never used Claude Code here: a wall of zeros says nothing.
  const quiet = !!s && !s.active_days && !usage?.claude && !usage?.claude_connected;

  return (
    <div className="aip">
      <div className="aip-limits">
        <LimitsBlock
          title={`Claude${usage?.claude_plan ? ` · ${usage.claude_plan}` : ""}`}
          l={usage?.claude}
          now={now}
          missing={
            usage?.claude_connected ? (
              <p className="muted">Waiting for Claude Code to report its limits. Start a new session there and send any message.</p>
            ) : (
              <div className="aip-connect">
                <p className="muted">Aru reads Claude's limits through Claude Code's status line.</p>
                <ConnectClaude onDone={refreshUsage} />
              </div>
            )
          }
        />
        <LimitsBlock title="Codex" l={usage?.codex} now={now} missing={<p className="muted">No Codex sessions found in the last few days.</p>} />
        {usage?.t3code?.map((p) => <T3Block key={p.id} p={p} now={now} />)}
      </div>

      <div className="aip-today">
        <h2 className="bay-h">{quiet ? "Claude Code activity" : "Claude Code today"}</h2>
        {quiet && <p className="muted">Tokens, sessions, streaks and your busiest projects show here once you use Claude Code on {THIS_COMPUTER}.</p>}
        {st.error && <p role="alert">Activity couldn’t load. <button className="btn sm" disabled={st.loading} onClick={() => void st.reload()}>Retry</button></p>}
        {!quiet && <div className="aip-figs">
          <Fig label="Output tokens" v={s ? count(s.today.output) : "--"} />
          <Fig label="Input tokens" v={s ? count(s.today.input) : "--"} />
          <Fig label="Cache reads" v={s ? count(s.today.cache_read) : "--"} />
          <Fig label="Messages" v={s ? count(s.today.messages) : "--"} />
          <Fig label="Tool calls" v={s ? count(s.today.tool_calls) : "--"} />
          <Fig label="Sessions" v={s ? count(s.sessions_today) : "--"} />
          <Fig label="Day streak" v={s ? String(s.streak) : "--"} />
        </div>}
        {usage?.antigravity && <AntigravityBlock a={usage.antigravity} now={now} />}
      </div>

      {!quiet && <div className="aip-heat">
        <h2 className="bay-h">
          16 weeks <span className="faint">· {s?.active_days ?? 0} active days{s?.busiest ? ` · busiest ${dayMonth(new Date(s.busiest.day + "T00:00").getTime(), now)} (${count(s.busiest.messages)})` : ""}</span>
        </h2>
        <div className="heat" role="img" aria-label="Claude Code messages per day, last 16 weeks">
          {cells.map((d, i) => (
            <i
              key={i}
              title={d ? `${d.day}: ${plural(d.messages, "message")}` : undefined}
              style={d && d.messages && d.day !== today ? { opacity: 0.25 + 0.75 * Math.sqrt(d.messages / max) } : undefined}
              className={d ? `${d.messages ? "on" : ""}${d.day === today ? " today" : ""}` : "pad"}
            />
          ))}
        </div>
      </div>}

      {!quiet && <div className="aip-proj">
        <h2 className="bay-h">Projects, last 7 days</h2>
        {(s?.projects_week ?? []).length === 0 && <p className="muted">No Claude Code work this week.</p>}
        <ul className="list">
          {(s?.projects_week ?? []).map((p) => {
            const total = (s?.projects_week ?? []).reduce((n, x) => n + x.messages, 0) || 1;
            const today = s?.projects_today.find((x) => x.project === p.project)?.messages ?? 0;
            return (
              <li key={p.project} className="proj">
                <span className="grow truncate">{p.project}</span>
                <span className="faint num">{today ? `${count(today)} today` : ""}</span>
                <span className="num">{Math.round((p.messages / total) * 100)}%</span>
              </li>
            );
          })}
        </ul>
      </div>}

      {!quiet && <small className="faint">Activity counts what Claude Code saves on {THIS_COMPUTER}. Conversations in the cloud aren't included.</small>}
    </div>
  );
}

function Fig({ label, v }: { label: string; v: string }) {
  return (
    <div className="fig">
      <Led text={v} dot={2.8} color={v === "--" ? "var(--ink-3)" : undefined} fit />
      <span className="faint">{label}</span>
    </div>
  );
}
