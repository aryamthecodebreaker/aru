import { useState } from "react";
import { AGENT_APP, api, errText, type Agent } from "../../lib/api";
import { duration } from "../../lib/format";
import { useNow, useSettings } from "../../lib/hooks";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";
import { JudgeControls } from "./judge";
import { ConnectClaude } from "./ai";

const WORD: Record<Agent["state"], string> = {
  ready: "READY",
  working: "WORKING",
  waiting: "NEEDS YOU",
  done: "DONE",
  failed: "STOPPED",
};

const RANK: Record<Agent["state"], number> = { waiting: 0, working: 1, failed: 2, ready: 3, done: 4 };

/** Who needs you first, then who's working, then the rest; the longest in
 *  each state on top, so rows hold still while agents work. */
export function byUrgency(agents: Agent[]): Agent[] {
  return [...agents].sort((a, b) => RANK[a.state] - RANK[b.state] || a.since - b.since || a.id.localeCompare(b.id));
}

/** Live sessions of Claude Code, Codex, Antigravity, T3 Code and ZCode,
 *  styled as a departure board. A Claude Code permission request can be
 *  answered right here. */
export function AgentsPanel() {
  const { agents, usage, refreshUsage } = useNotch();
  const now = useNow(1000);
  const asks = agents.filter((a) => a.ask).sort((a, b) => a.ask!.until - b.ask!.until);

  const judge = <JudgeControls agents={agents} connected={!!usage?.claude_connected} />;

  if (agents.length === 0) {
    return (
      <div className="agents">
        {judge}
        <div className="agents-empty">
          <Led text="NO AGENTS RUNNING" dot={3} color="var(--ink-3)" fit />
          {usage?.claude_connected ? (
            <p className="muted">Start Claude Code, Codex, Antigravity, T3 Code or ZCode and each session shows up here: what it's doing, when it needs you, and when it's done.</p>
          ) : (
            <>
              <p className="muted">Codex, Antigravity, T3 Code and ZCode sessions show up by themselves. For Claude Code, connect it once: Aru adds a few small hooks to Claude Code's settings and keeps a backup.</p>
              <ConnectClaude onDone={refreshUsage} />
            </>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="agents">
      {asks.map((a) => (
        <AskCard key={a.ask!.id} a={a} />
      ))}
      <ul className="list agents-board" aria-label="Coding agents">
        <li className="agents-row head" aria-hidden>
          <span>Status</span>
          <span>Project</span>
          <span>Doing</span>
          <span className="num">Time</span>
        </li>
        {byUrgency(agents).map((a) => (
          <li key={a.tool + a.id} className={`agents-row ${a.state}`}>
            <Led text={WORD[a.state]} dot={2.2} color={a.state === "waiting" || a.state === "working" ? undefined : a.state === "failed" ? "var(--danger)" : "var(--ink-3)"} />
            <span className="truncate agents-proj" title={a.cwd}>
              {a.project}
              <span className="faint"> · {AGENT_APP[a.tool] ?? a.tool}</span>
            </span>
            <span className="truncate faint" title={a.note ?? a.prompt ?? ""}>
              {a.note ?? a.prompt ?? (a.state === "ready" ? "Waiting for a prompt" : a.tool !== "claude" && a.state === "working" ? `${AGENT_APP[a.tool] ?? "Agent"} task` : "")}
            </span>
            <span className="num faint">{duration(Math.max(0, now / 1000 - a.since))}</span>
          </li>
        ))}
      </ul>
      {judge}
    </div>
  );
}

function AskCard({ a }: { a: Agent }) {
  const ask = a.ask!;
  const now = useNow(1000);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // Rust decides when the wait ends; this only counts down to it.
  const left = Math.ceil(ask.until - now / 1000);
  const answer = (allow: boolean) => {
    setBusy(true);
    api
      .agentsDecide(ask.id, allow)
      .then((ok) => !ok && setErr("Claude didn't get this answer. Answer it where Claude is asking."))
      .catch((e) => setErr(errText(e)))
      .finally(() => setBusy(false));
  };
  // Leave without choosing: Claude Code asks in the terminal as usual.
  const handOff = () => {
    setBusy(true);
    api
      .agentsHandOff(ask.id)
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  const live = ask.can_answer && !err && left > 0;
  return (
    <section className="ask" aria-label={`${a.project} asks for permission`}>
      <div className="ask-head">
        <Led text={`${a.project.toUpperCase()} ASKS`} dot={2.4} fit />
        <span className="faint grow">wants to use {ask.tool}</span>
        {live && <span className="faint num">{left > 90 ? duration(left) : `${left}s`}</span>}
      </div>
      {(ask.full || ask.detail) && <code className="ask-detail">{ask.full || ask.detail}</code>}
      {ask.judge && (
        <div className="judge-advice" title={ask.judge.rule_id}>
          <strong className={ask.judge.verdict}>Judge · {ask.judge.verdict}</strong> {ask.judge.reason}
        </div>
      )}
      {live ? (
        <div className="ask-btns">
          <button className="btn primary sm" disabled={busy} onClick={() => answer(true)}>
            Allow once
          </button>
          <button className="btn sm" disabled={busy} onClick={() => answer(false)}>
            Deny
          </button>
          <button className="btn sm ghost" disabled={busy} onClick={handOff}>
            Answer in terminal
          </button>
        </div>
      ) : (
        <p className="faint">{err ?? ask.why ?? "Answer it where Claude is asking."}</p>
      )}
    </section>
  );
}

/** "Approve from the notch" for the Settings view. */
export function useAgentApprove() {
  const { s } = useSettings();
  const [err, setErr] = useState<string | null>(null);
  const set = (on: boolean, hold?: number) =>
    void api
      .agentsSetApprove(on, hold)
      .then(() => setErr(null))
      .catch((e) => setErr(errText(e)));
  return { on: s["agents.approve"] === "1", hold: Number(s["agents.hold"]) || 45, err, set };
}
