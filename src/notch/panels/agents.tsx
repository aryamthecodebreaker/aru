import { useEffect, useState } from "react";
import { agentLabel, AGENT_APP, api, errText, type Agent, type AgentAlways, type AgentAsk, type PlanChoice } from "../../lib/api";
import { duration } from "../../lib/format";
import { useAsync, useNow, useSettings } from "../../lib/hooks";
import { THIS_COMPUTER } from "../../lib/platform";
import { Led } from "../../ui/Led";
import { useFeatures } from "../../lib/features";
import { useNotch } from "../data";
import type { PanelProps } from ".";
import { JudgeControls } from "./judge";
import { ConnectClaude } from "./ai";

const WORD: Record<Agent["state"], string> = {
  ready: "IDLE",
  working: "WORKING",
  waiting: "NEEDS YOU",
  done: "DONE",
  failed: "STOPPED",
};

const RANK: Record<Agent["state"], number> = { waiting: 0, working: 1, failed: 2, ready: 3, done: 4 };

/** Who needs you first, then who's working, then the rest; the longest in
 *  each state on top, so rows hold still while agents work. Finished ones the
 *  other way round: the one an alert was just about comes first. */
export function byUrgency(agents: Agent[]): Agent[] {
  return [...agents].sort((a, b) => RANK[a.state] - RANK[b.state] || (a.state === "done" ? b.since - a.since : a.since - b.since) || a.id.localeCompare(b.id));
}

/** A session's project, with the folder above it when another session's project
 *  has the same name ("client-a/api"), or its whole path when that is shared too. */
export function projectName(a: Agent, agents: Agent[]): string {
  const parts = (x: Agent) => (x.cwd ?? "").split(/[\\/]+/).filter(Boolean);
  const place = (x: Agent) => parts(x).join("/").toLowerCase();
  const twins = agents.filter((b) => b.project === a.project && place(b) !== place(a));
  if (!twins.length || a.project === "Chat" || parts(a).length < 2) return a.project;
  const short = (x: Agent) => parts(x).slice(-2).join("/");
  return twins.some((b) => short(b).toLowerCase() === short(a).toLowerCase()) ? a.cwd : short(a);
}

/** Live sessions of every coding agent Aru knows, styled as a departure
 *  board. Permission requests from Claude Code, Codex, Copilot, Antigravity, OpenCode and Kilo,
 *  and Claude's questions and plans, can be answered right here. */
export function AgentsPanel({ go }: PanelProps) {
  const { agents, usage, refreshUsage } = useNotch();
  const now = useNow(1000);
  const [showErr, setShowErr] = useState<string | null>(null);
  const asks = agents.filter((a) => a.ask).sort((a, b) => a.ask!.until - b.ask!.until);

  const judge = <JudgeControls agents={agents} connected={!!usage?.claude_connected} />;

  if (agents.length === 0) {
    return (
      <div className="agents">
        {judge}
        <div className="agents-empty">
          <Led text="NO AGENTS RUNNING" dot={3} color="var(--ink-3)" fit />
          <p className="muted">Start Claude Code, Codex, Copilot CLI, OpenCode, Kilo, Antigravity, T3 Code or ZCode and each session shows up here: what it's doing, when it needs you, and when it's done.</p>
          <EmptyOffer claude={!!usage && !usage.claude_connected} onClaude={refreshUsage} />
          <LocalOnly go={go} />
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
          <span>Session</span>
          <span>Doing</span>
          <span className="num">Time</span>
          <span />
        </li>
        {byUrgency(agents).map((a) => (
          <li key={a.tool + a.id} className={`agents-row ${a.state}`}>
            <Led text={WORD[a.state]} dot={2.2} color={a.state === "waiting" || a.state === "working" ? undefined : a.state === "failed" ? "var(--danger)" : "var(--ink-3)"} fit />
            <span className="truncate agents-proj" title={[agentLabel(a), a.cwd].filter(Boolean).join(" · ")}>
              {a.title || projectName(a, agents)}
              {a.title ? (
                <small className="faint truncate">
                  {a.project === "Chat" ? `${AGENT_APP[a.tool]} chat` : `${AGENT_APP[a.tool] ?? a.tool} in ${projectName(a, agents)}`}
                </small>
              ) : (
                <span className="faint"> · {AGENT_APP[a.tool] ?? a.tool}</span>
              )}
            </span>
            <span className="truncate faint" title={doing(a)}>
              {doing(a)}
            </span>
            <span className="num faint">{duration(Math.max(0, now / 1000 - a.since))}</span>
            <ShowButton a={a} onError={setShowErr} />
          </li>
        ))}
      </ul>
      {showErr && (
        <p className="err" role="alert">
          {showErr}
        </p>
      )}
      <ClaudeHint agents={agents} />
      <CodexHint agents={agents} />
      <LinkHint tool="copilot" agents={agents} />
      <LinkHint tool="antigravity" agents={agents} />
      <LinkHint tool="opencode" agents={agents} />
      <LinkHint tool="kilo" agents={agents} />
      {judge}
      <LocalOnly go={go} />
    </div>
  );
}

/** With nothing running, the agents on this computer that aren't connected
 *  yet: sessions started after connecting ask here from the first request. */
function EmptyOffer({ claude, onClaude }: { claude: boolean; onClaude: () => unknown }) {
  const { s } = useSettings();
  const here = useAsync(() => api.agentsHere()).data;
  if (!here) return null;
  const rest = here.filter((t): t is OtherTool => t !== "claude");
  const askClaude = claude && (here.includes("claude") || !rest.length);
  return (
    <>
      {(askClaude || rest.some((t) => s[`agents.${t}`] !== "1")) && <p className="muted">Connect the ones you use to answer them from here too. Aru adds a few small hooks to their settings.</p>}
      <div className="agents-offer">
        {askClaude && <ConnectClaude onDone={onClaude} />}
        {rest.map((t) => (
          <ConnectAgent key={t} tool={t} />
        ))}
      </div>
    </>
  );
}

/** "Connect Codex" and the like; then what is left to do, if anything. */
export function ConnectAgent({ tool }: { tool: OtherTool }) {
  const codex = useCodexApprove();
  const link = useLinkApprove(tool as LinkedTool);
  const { on, err, busy, set } = tool === "codex" ? codex : link;
  const left = tool === "codex" ? (codex.heard ? null : CODEX_TRUST) : link.fresh ? linkNote(tool) : null;
  if (on) return left && <p className="faint">{left}</p>;
  return (
    <>
      <button className="btn sm" disabled={busy} onClick={() => set(true)}>
        Connect {AGENT_APP[tool]}
      </button>
      {err && (
        <p className="err" role="alert">
          {err}
        </p>
      )}
    </>
  );
}

/** What this list can't know, so a missing conversation isn't a riddle. */
function LocalOnly({ go }: { go: (panel: string) => void }) {
  const cloud = useFeatures().panelOn("cloud");
  return (
    <div className="agents-local">
      <span className="faint">Aru sees agents that run on {THIS_COMPUTER}. Conversations in the cloud don't show here.</span>
      {cloud && (
        <button
          className="btn sm ghost"
          onClick={() => go("cloud")}
        >
          Send a task to the cloud
        </button>
      )}
    </div>
  );
}

/** What a session is doing, in words. */
export function doing(a: Agent): string {
  if (a.note) return a.note;
  if (a.state === "ready") return "Waiting for your next message";
  if (a.prompt) return a.prompt;
  if (a.state === "done") return "Finished its turn";
  return a.state === "working" ? "Working on a task" : "";
}

/** What to say when an answer didn't get there. */
const missed = (a: Agent) => `${AGENT_APP[a.tool]} didn't get this answer. Answer it where ${AGENT_APP[a.tool]} is asking.`;

/** Where a session runs, in the words of its buttons. */
const placeOf = (a: Agent) => (a.inside ? AGENT_APP[a.inside] : a.place === "window" || (!a.place && a.tool !== "claude") ? AGENT_APP[a.tool] : (a.place ?? "terminal"));

/** Two sessions in one folder are told apart by what they were asked. */
export function showLabel(a: Agent, agents: Agent[]) {
  const twin = agents.some((b) => b.id !== a.id && agentLabel(b) === agentLabel(a) && placeOf(b) === placeOf(a));
  return `Show ${placeOf(a)} for ${agentLabel(a)}${twin && a.prompt ? `: ${a.prompt}` : ""}`;
}

/** Bring the session's window forward. */
function ShowButton({ a, className = "btn sm ghost", onError }: { a: Agent; className?: string; onError: (message: string) => void }) {
  const { agents } = useNotch();
  if (!a.place) return null;
  return (
    <button className={className} aria-label={showLabel(a, agents)} title="Brings its window to the front" onClick={() => void api.agentsShow(a.id).catch((e) => onError(errText(e)))}>
      Show {placeOf(a)}
    </button>
  );
}

const ASKS: Record<AgentAsk["kind"], string> = { tool: "asks for permission", question: "has a question", plan: "has a plan ready" };

/** When the last answer was sent or arrived. Another request, new or already
 *  on screen, can take the same place at once, and a double click must not
 *  answer that one too: every card waits this out. */
let answeredAt = 0;
const SETTLE_MS = 700;
const settling = () => Date.now() - answeredAt < SETTLE_MS;
const cards = new Set<() => void>();
function answered() {
  answeredAt = Date.now();
  cards.forEach((look) => look());
}
function useSettling(): boolean {
  const [on, setOn] = useState(settling);
  useEffect(() => {
    let t = 0;
    const look = () => {
      window.clearTimeout(t);
      setOn(settling());
      if (settling()) t = window.setTimeout(look, answeredAt + SETTLE_MS - Date.now());
    };
    look();
    cards.add(look);
    return () => {
      cards.delete(look);
      window.clearTimeout(t);
    };
  }, []);
  return on;
}

function AskCard({ a }: { a: Agent }) {
  const { agents } = useNotch();
  const ask = a.ask!;
  const now = useNow(1000);
  const [sending, setBusy] = useState(false);
  const busy = useSettling() || sending;
  const [err, setErr] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  // Rust decides when the wait ends; this only counts down to it.
  const left = Math.ceil(ask.until - now / 1000);
  const live = ask.can_answer && !err && left > 0;
  const send = (answer: () => Promise<boolean>) => {
    if (settling()) return;
    setBusy(true);
    answered();
    answer()
      .then((ok) => !ok && setErr(missed(a)))
      .catch((e) => setErr(errText(e)))
      .finally(() => {
        answered();
        setBusy(false);
      });
  };
  // Leave without choosing: the agent asks where it runs, so go there too.
  const handOff = () => {
    if (settling()) return;
    setBusy(true);
    answered();
    api
      .agentsHandOff(ask.id)
      .then(() => (a.place ? api.agentsShow(a.id) : undefined))
      .catch((e) => setNote(errText(e)))
      .finally(() => {
        answered();
        setBusy(false);
      });
  };
  const leave = (
    <button className="btn sm ghost" disabled={busy} onClick={handOff}>
      Answer in {placeOf(a)}
    </button>
  );
  const Body = ask.kind === "question" ? QuestionAsk : ask.kind === "plan" ? PlanAsk : ToolAsk;
  return (
    <section className="ask" aria-label={`${a.title || projectName(a, agents)} ${ASKS[ask.kind]}`}>
      <div className="ask-head">
        <Led text={`${agentLabel(a).toUpperCase()} ASKS`} dot={2.4} fit />
        <span className="faint grow">{ask.kind === "question" ? `${AGENT_APP[a.tool]} has a question` : ask.kind === "plan" ? "Its plan is ready" : `wants to use ${ask.tool}`}</span>
        {live && <span className="faint num">{left > 90 ? duration(left) : `${left}s`} left</span>}
      </div>
      {/* Two projects can share a name: the folder says which one you answer. */}
      {a.cwd && a.project !== "Chat" && <p className="faint ask-where">In {a.cwd}</p>}
      <Body ask={ask} live={live} busy={busy} send={send} leave={leave} />
      {!live && (
        <div className="ask-btns">
          <p className="faint grow">{err ?? ask.why ?? `Answer it where ${AGENT_APP[a.tool]} is asking.`}</p>
          <ShowButton a={a} onError={setNote} />
        </div>
      )}
      {note && (
        <p className="err" role="alert">
          {note}
        </p>
      )}
    </section>
  );
}

type AskBody = { ask: AgentAsk; live: boolean; busy: boolean; send: (answer: () => Promise<boolean>) => void; leave: React.ReactNode };

/** Where an "Always allow" rule counts, and how to take it back. */
const SCOPE: Record<AgentAlways["scope"], string> = {
  session: "Until this session ends.",
  project: "In this project, from now on. Undo it with /permissions in Claude Code.",
  team: "In this project, for everyone who works on it. Undo it with /permissions in Claude Code.",
  everywhere: "In all your projects, from now on. Undo it with /permissions in Claude Code.",
};

/** The second step of "Always allow": what it covers, before it counts. */
function AlwaysAsk({ always, busy, onAllow, onBack }: { always: AgentAlways; busy: boolean; onAllow: () => void; onBack: () => void }) {
  return (
    <div className="ask-always" role="group" aria-label="Always allow">
      <strong>Claude won't ask again for:</strong>
      <ul>
        {always.rules.map((r) => (
          <li key={r.what + r.value}>
            {r.what} {r.value && <code>{r.value}</code>}
          </li>
        ))}
      </ul>
      <p className="faint">{SCOPE[always.scope]}</p>
      <div className="ask-btns">
        <button className="btn primary sm" disabled={busy} onClick={onAllow}>
          Always allow
        </button>
        <button className="btn sm" autoFocus disabled={busy} onClick={onBack}>
          Back
        </button>
      </div>
    </div>
  );
}

function ToolAsk({ ask, live, busy, send, leave }: AskBody) {
  const [asking, setAsking] = useState(false);
  return (
    <>
      {(ask.full || ask.detail) && <code className="ask-detail">{ask.full || ask.detail}</code>}
      {ask.judge && (
        <div className="judge-advice" title={ask.judge.rule_id}>
          <strong className={ask.judge.verdict}>Judge · {ask.judge.verdict}</strong> {ask.judge.reason}
        </div>
      )}
      {live && asking && ask.always && <AlwaysAsk always={ask.always} busy={busy} onAllow={() => send(() => api.agentsAlways(ask.id))} onBack={() => setAsking(false)} />}
      {live && !(asking && ask.always) && (
        <div className="ask-btns">
          <button className="btn primary sm" disabled={busy} onClick={() => send(() => api.agentsDecide(ask.id, true))}>
            Allow once
          </button>
          {ask.always && (
            <button className="btn sm" disabled={busy} title="Shows what it covers first" onClick={() => setAsking(true)}>
              Always allow…
            </button>
          )}
          <button className="btn sm" disabled={busy} onClick={() => send(() => api.agentsDecide(ask.id, false))}>
            Deny
          </button>
          {leave}
        </div>
      )}
    </>
  );
}

/** What's picked and typed so far, per request: the board can fold away
 *  halfway through without losing it. */
const drafts = new Map<number, Draft[]>();
export type Draft = { picked: string[]; own: string };

function useDraft(id: number, count: number): [Draft[], (i: number, d: Draft) => void] {
  const [all, setAll] = useState<Draft[]>(() => drafts.get(id) ?? Array.from({ length: count }, () => ({ picked: [], own: "" })));
  const change = (i: number, d: Draft) => {
    const next = all.map((x, n) => (n === i ? d : x));
    // Only requests still open matter; forget the oldest.
    drafts.delete(id);
    drafts.set(id, next);
    if (drafts.size > 8) drafts.delete(drafts.keys().next().value!);
    setAll(next);
  };
  return [all, change];
}

/** One question's answer: its picks, then the user's own words. */
export const answerOf = (d: Draft): string[] => [...d.picked, d.own.trim()].filter(Boolean);

/** Pick a choice. With one answer allowed it replaces everything else, own
 *  words included; picking it again takes it back. */
export function pickChoice(d: Draft, label: string, multi: boolean): Draft {
  if (d.picked.includes(label)) return { ...d, picked: d.picked.filter((x) => x !== label) };
  return multi ? { ...d, picked: [...d.picked, label] } : { picked: [label], own: "" };
}

function QuestionAsk({ ask, live, busy, send, leave }: AskBody) {
  const [draft, change] = useDraft(ask.id, ask.questions.length);
  const ready = draft.every((d) => answerOf(d).length > 0);
  const submit = () => {
    if (ready && !busy) send(() => api.agentsAnswer(ask.id, Object.fromEntries(ask.questions.map((q, i) => [q.question, answerOf(draft[i])]))));
  };
  return (
    <>
      {ask.questions.map((q, i) => {
        const d = draft[i];
        const preview = q.options.find((o) => o.preview && d.picked.includes(o.label))?.preview;
        return (
          <fieldset key={q.question} className="ask-q" disabled={!live || busy}>
            <legend>
              {q.question}
              {q.multi && <span className="faint"> Pick any that fit.</span>}
            </legend>
            <div className="ask-options">
              {q.options.map((o) => (
                <button key={o.label} type="button" className="ask-option" aria-pressed={d.picked.includes(o.label)} onClick={() => change(i, pickChoice(d, o.label, q.multi))}>
                  <strong>{o.label}</strong>
                  {o.description && <span>{o.description}</span>}
                </button>
              ))}
            </div>
            {preview && <code className="ask-detail">{preview}</code>}
            <input
              className="field"
              placeholder="Or type your own answer"
              aria-label={`Your own answer to: ${q.question}`}
              value={d.own}
              onChange={(e) => change(i, { picked: q.multi || !e.target.value.trim() ? d.picked : [], own: e.target.value })}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.nativeEvent.isComposing) submit();
              }}
            />
          </fieldset>
        );
      })}
      {live && (
        <div className="ask-btns">
          <button className="btn primary sm" disabled={busy || !ready} onClick={submit}>
            {ask.questions.length > 1 ? "Send answers" : "Send answer"}
          </button>
          {leave}
        </div>
      )}
    </>
  );
}

function PlanAsk({ ask, live, busy, send, leave }: AskBody) {
  const [[d], change] = useDraft(ask.id, 1);
  const answer = (choice: PlanChoice) => send(() => api.agentsAnswerPlan(ask.id, choice, d.own));
  // With a note typed, starting would drop it: only sending it back is left.
  const noted = !!d.own.trim();
  return (
    <>
      <code className="ask-detail ask-plan" tabIndex={0} aria-label="Claude's plan">
        {ask.full}
      </code>
      {live && (
        <>
          <input
            className="field"
            placeholder="Want something changed? Say what"
            aria-label="What to change in the plan"
            value={d.own}
            disabled={busy}
            onChange={(e) => change(0, { picked: [], own: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.nativeEvent.isComposing && noted) answer("keep");
            }}
          />
          <div className="ask-btns">
            <button className={`btn sm ${noted ? "" : "primary"}`} disabled={busy || noted} onClick={() => answer("ask")}>
              Start, ask before edits
            </button>
            <button className="btn sm" disabled={busy || noted} onClick={() => answer("edits")}>
              Start, allow edits
            </button>
            <button className={`btn sm ${noted ? "primary" : ""}`} disabled={busy} onClick={() => answer("keep")}>
              {noted ? "Send changes" : "Keep planning"}
            </button>
            {leave}
          </div>
        </>
      )}
    </>
  );
}

/** Codex can be answered here too, once its hooks are on. Shown under the
 *  board while a Codex session is running and it isn't set up yet. */
function CodexHint({ agents }: { agents: Agent[] }) {
  const codex = useCodexApprove();
  if (!agents.some((a) => a.tool === "codex") || (codex.on && codex.heard)) return null;
  return (
    <div className="codex-hint">
      <p className={codex.err ? "err grow" : "faint grow"} role={codex.err ? "alert" : undefined}>
        {codex.err ?? (codex.on ? CODEX_TRUST : "Allow or Deny Codex's requests here too.")}
      </p>
      {!codex.on && (
        <button className="btn sm" disabled={codex.busy} onClick={() => codex.set(true)}>
          Connect Codex
        </button>
      )}
    </div>
  );
}

export const CODEX_TRUST = "One step left: start a new Codex session. When it says hooks need review, trust the ones from Aru.";

/** "Approve Codex from the notch", for Settings and the board. */
export function useCodexApprove() {
  const { s } = useSettings();
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (on: boolean) => {
    setBusy(true);
    void (on ? api.codexConnect() : api.codexDisconnect())
      .then(() => setErr(null))
      .catch((e) => setErr(errText(e)))
      .finally(() => setBusy(false));
  };
  /** Codex has run Aru's hooks, so the user trusted them there. */
  return { on: s["agents.codex"] === "1", heard: s["agents.codex_heard"] === "1", err, busy, set };
}

/** Agents whose requests come here once Aru has put a small hook or plugin into
 *  their folder. */
export type LinkedTool = "copilot" | "antigravity" | "opencode" | "kilo";
/** Every agent but Claude Code that can be answered here. */
export type OtherTool = LinkedTool | "codex";

/** They load it when a session starts. */
export const linkNote = (tool: LinkedTool) => `Works in ${AGENT_APP[tool]} sessions you start from now on. Restart the ones already open.`;

/** Claude Code's sessions show by themselves; answering them needs its hooks.
 *  Connecting switched answering on only from 0.3.43, so whoever connected
 *  before that and never chose is offered it here. */
function ClaudeHint({ agents }: { agents: Agent[] }) {
  const { usage, refreshUsage } = useNotch();
  const { s } = useSettings();
  const approve = useAgentApprove();
  if (!usage || !agents.some((a) => a.tool === "claude")) return null;
  if (usage.claude_connected) {
    if (s["agents.approve"]) return null;
    return (
      <div className="codex-hint">
        <p className={approve.err ? "err grow" : "faint grow"} role={approve.err ? "alert" : undefined}>
          {approve.err ?? "Allow or Deny Claude Code's requests here too."}
        </p>
        <button className="btn sm" onClick={() => approve.set(true)}>
          Turn on
        </button>
      </div>
    );
  }
  return (
    <div className="codex-hint">
      <p className="faint grow">Connect Claude Code to answer its questions here and see its limits.</p>
      <ConnectClaude onDone={refreshUsage} />
    </div>
  );
}

/** The same offer for the others, until it's taken. */
function LinkHint({ tool, agents }: { tool: LinkedTool; agents: Agent[] }) {
  const link = useLinkApprove(tool);
  // Open sessions need a restart: said until a new one is heard.
  if (!agents.some((a) => a.tool === tool) || (link.on && !link.fresh)) return null;
  return (
    <div className="codex-hint">
      <p className={link.err ? "err grow" : "faint grow"} role={link.err ? "alert" : undefined}>
        {link.err ?? (link.on ? linkNote(tool) : `Allow or Deny ${AGENT_APP[tool]}'s requests here too.`)}
      </p>
      {!link.on && (
        <button className="btn sm" disabled={link.busy} onClick={() => link.set(true)}>
          Connect {AGENT_APP[tool]}
        </button>
      )}
    </div>
  );
}

/** "Approve ... from the notch" for one of those, for Settings and the board. */
export function useLinkApprove(tool: LinkedTool) {
  const { s } = useSettings();
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (on: boolean) => {
    setBusy(true);
    void (on ? api.agentConnect(tool) : api.agentDisconnect(tool))
      .then(() => setErr(null))
      .catch((e) => setErr(errText(e)))
      .finally(() => setBusy(false));
  };
  return { on: s[`agents.${tool}`] === "1", fresh: s[`agents.${tool}_fresh`] === "1", err, busy, set };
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
