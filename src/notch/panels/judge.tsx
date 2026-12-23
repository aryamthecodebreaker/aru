import { useState } from "react";
import { agentLabel, api, errText, type Agent, type JudgeMode } from "../../lib/api";
import { useAsync, useEvent, useSettings } from "../../lib/hooks";
import { Seg } from "../../ui/controls";

const modes: { value: JudgeMode; label: string }[] = [
  { value: "manual", label: "Manual" },
  { value: "assisted", label: "Assisted" },
  { value: "auto", label: "Auto" },
];

export function JudgeControls({ agents, connected }: { agents: Agent[]; connected: boolean }) {
  const { s } = useSettings();
  const status = useAsync(api.judgeStatus);
  useEvent("judge:changed", status.reload);
  const [configuring, setConfiguring] = useState(false);
  const [choice, setChoice] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const state = status.data;
  if (!state) return status.error ? <p role="alert">{status.error} <button className="btn sm" disabled={status.loading} onClick={() => void status.reload()}>Retry</button></p> : null;
  // Judge only answers Claude Code, so it stays out of the way until that's connected.
  if (!connected && !state.history.length) return null;
  const enabled = connected && s["agents.approve"] === "1";
  const sessions = agents.filter((a) => a.tool === "claude" && a.cwd);
  const key = (a: Agent) => JSON.stringify([a.id, a.cwd]);
  const selected = sessions.find((a) => key(a) === choice);
  const run = async (action: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await action();
      setConfiguring(false);
      setChoice("");
      await status.reload();
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const choose = (mode: JudgeMode) => {
    if (mode === "auto") {
      setConfiguring(true);
      setChoice("");
      setError("");
    } else {
      void run(() => api.judgeConfigure(mode));
    }
  };
  return (
    <section className="judge" aria-label="Aru Judge">
      <div className="judge-row">
        <strong>Aru Judge <small className="judge-preview muted">Experimental</small></strong>
        {enabled ? (
          <Seg value={state.mode} options={modes} onChange={choose} label="Judge mode" />
        ) : (
          <span className="muted">Enable “Approve from the notch” in Claude Code settings.</span>
        )}
      </div>
      {enabled && state.mode === "manual" && !configuring && <small className="muted">You answer every request yourself. Assisted adds a suggestion and why.</small>}
      {enabled && state.mode === "assisted" && !configuring && <small className="muted">Each new Claude Code request comes with a suggestion. You decide.</small>}
      {state.mode === "auto" && (
        <div className="judge-row">
          <span className="truncate" title={[state.cwd, state.session].filter(Boolean).join(" · ")}>Auto · {state.cwd} · {state.session?.slice(0, 8)}</span>
          <button className="btn sm" disabled={busy} onClick={() => choose(state.assist ? "assisted" : "manual")}>Stop Auto</button>
        </div>
      )}
      {enabled && configuring && (
        <div className="judge-confirm">
          <p>In the session you pick, Auto allows changes to source files in its folder and plain test, build and lint commands like “npm test”. Those run the project's own code, so pick a project you trust. It denies known risks, like deleting folders. Everything else Claude Code asks about still comes to you.</p>
          <select disabled={busy} aria-label="Claude Code session" value={selected ? choice : ""} onChange={(e) => setChoice(e.target.value)}>
            <option value="">{sessions.length ? "Choose a session…" : "Start a Claude Code session first"}</option>
            {sessions.map((a) => <option key={key(a)} value={key(a)}>{agentLabel(a)} · {a.id.slice(0, 8)} · {a.cwd}</option>)}
          </select>
          {selected && <code>{selected.cwd} · {selected.id}</code>}
          <div className="judge-row">
            <small className="muted">Ends with the session, or when Aru restarts.</small>
            <button className="btn sm ghost" disabled={busy} onClick={() => { setConfiguring(false); setChoice(""); setError(""); }}>Cancel</button>
            <button className="btn sm primary" disabled={!selected || busy} onClick={() => selected && void run(() => api.judgeConfigure("auto", selected))}>Enable Auto</button>
          </div>
        </div>
      )}
      {(error || status.error) && <p role="alert">{error || status.error}</p>}
      {state.history.length > 0 && (
        <details>
          <summary>Recent decisions ({state.history.length})</summary>
          <div className="judge-row">
            <small className="muted">The last 32, until Aru quits.</small>
            <button className="btn sm ghost" disabled={busy} onClick={() => void run(api.judgeClear)}>Clear history</button>
          </div>
          <ol className="judge-log">
            {state.history.map(({ at, decision, outcome }, i) => (
              <li key={i}>
                <span className="num muted">{new Date(at * 1000).toLocaleTimeString()}</span>
                <strong className={decision.verdict}>{decision.verdict}</strong>
                <span>{decision.reason} <span className="muted">· {outcome} · {decision.rule_id}</span></span>
              </li>
            ))}
          </ol>
        </details>
      )}
    </section>
  );
}
