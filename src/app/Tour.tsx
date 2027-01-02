import { emit } from "@tauri-apps/api/event";
import { ArrowUp, Bot, Check, Inbox, LayoutGrid, Pin, Search, Timer } from "../ui/icons";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AGENT_APP, api, type AgentTool } from "../lib/api";
import { useAsync, useEvent, useSettings } from "../lib/hooks";
import { IS_LINUX, IS_MAC, LINUX_CAN, THIS_COMPUTER } from "../lib/platform";
import { prettyHotkey } from "../notch/command";
import { PANELS, panelById } from "../notch/panels";
import { ConnectClaude } from "../notch/panels/ai";
import { ConnectAgent, type OtherTool } from "../notch/panels/agents";
import { GoogleG } from "../ui/GoogleG";
import { Led } from "../ui/Led";
import { Seg } from "../ui/controls";

const mac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);
const TRAY = mac ? "menu bar icon" : "tray icon";
const RESIZE = mac ? "Hold Control or Option and scroll" : "Hold Ctrl and scroll";

type Step = { id: string; board: string; title: string; body: ReactNode };

/** Pokes the notch so it shows a short LED message, as if it's waving. */
const wave = (title: string, body: string) => void emit("notch:alert", { kind: "tour", title, body, art: null }).catch(() => {});

const agentName = (t: AgentTool) => (t === "claude" ? "Claude Code" : AGENT_APP[t]);

/** A few to start with, minus any this system leaves out. */
const FIRST: [id: string, what: string][] = [
  ["home", "Your day at a glance"],
  ["agents", "Claude Code, Codex and others: when they need you"],
  ["media", "Controls for whatever is playing"],
  ["timers", "Countdowns, focus blocks, water"],
  ["clipboard", "Everything you copied lately"],
  ["shelf", "Drop files on the notch to keep them handy"],
  ["tools", IS_LINUX ? LINUX_CAN.screen ? "Small power tools: colour picker, screen ruler, world clock" : "Small power tools: world clock, bulk rename, paste as" : "Small power tools: text grab, colour picker, window layouts"],
];

/**
 * First-run tour: a small departure board over the main window. With coding
 * agents on this computer it starts by offering to connect them. Then it
 * points at the notch, waits for one hover, shows the panels and the search,
 * and ends on optional first things to set up (a timer, email). Skip and Esc
 * just close it; email setup opens only when asked for.
 */
export function Tour({ onClose }: { onClose: (setup?: boolean | "google") => void }) {
  const { s, set } = useSettings();
  const [i, setI] = useState(0);
  const [opened, setOpened] = useState(false);
  // The id of the timer started from the last step, so it can be cancelled.
  const [trial, setTrial] = useState<number | null>(null);
  // A double click would start a second timer before the first id arrives.
  const starting = useRef(false);
  const startTrial = async () => {
    if (starting.current) return;
    starting.current = true;
    try {
      const list = await api.timerStart("First timer", "timer", 60);
      const ids = list.filter((x) => x.label === "First timer").map((x) => x.id);
      if (ids.length) setTrial(Math.max(...ids));
    } catch {
      setTrial(null);
    } finally {
      starting.current = false;
    }
  };
  const next = useRef<HTMLButtonElement>(null);
  useEvent("tour:notch-opened", () => setOpened(true));
  // The command bar's shortcut is whichever one was free on this PC.
  const [claude, setClaude] = useState(false);
  const usage = useAsync(() => api.usage()).data;
  const claudeOn = claude || !!usage?.claude_connected;
  const found = useAsync(() => api.agentsHere());
  const here = found.data ?? [];
  const [hotkey, setHotkey] = useState<string | null>(null);
  useEffect(() => {
    api
      .commandStatus()
      .then((c) => setHotkey(c.active ? prettyHotkey(c.active) : null))
      .catch(() => {});
  }, []);

  const one = here.length === 1;
  // Codex isn't there until it has trusted the hooks; ConnectAgent says so.
  const isOn = (t: AgentTool) => (t === "claude" ? claudeOn : s[`agents.${t}`] === "1" && (t !== "codex" || s["agents.codex_heard"] === "1"));
  const steps: Step[] = [
    ...(here.length
      ? [
          {
            id: "agents",
            board: "YOUR AGENTS",
            title: `Connect ${one ? agentName(here[0]) : "your coding agents"} to Aru`,
            body: (
              <>
                <p>
                  Aru found {one ? "it" : "these"} on {THIS_COMPUTER}. When {one ? "it needs" : "one needs"} you, the notch at the top of your screen tells you, and you can answer right there.
                </p>
                <ul className="tour-setup tour-found">
                  {here.map((t) => (
                    <li key={t}>
                      <Bot aria-hidden />
                      <b className="grow">{agentName(t)}</b>
                      {isOn(t) && (
                        <span className="tour-on" role="status">
                          <Check aria-hidden /> Connected
                        </span>
                      )}
                      {t !== "claude" ? <ConnectAgent tool={t as OtherTool} /> : !claudeOn && <ConnectClaude onDone={() => setClaude(true)} />}
                    </li>
                  ))}
                </ul>
                <p className="faint">Connecting adds a few small hooks to {one ? "its" : "their"} settings. You can undo it in Aru's Settings.</p>
              </>
            ),
          },
        ]
      : []),
    {
      id: "notch",
      board: "LOOK UP",
      title: "Aru lives at the top of your screen",
      body: (
        <>
          <p className="tour-up">
            <ArrowUp aria-hidden /> See the black pill waving at you? That's the notch. It shows the time, weather, what's playing and what's next on its own.
          </p>
          <ul className="tour-tips">
            <li>
              <span className="grow">Drag it along the top edge, or pick a spot.</span>
              <Seg
                label="Notch position"
                value={s["notch.position"] || (IS_MAC ? "center" : "left")}
                onChange={(v) => void set("notch.position", v)}
                options={[
                  { value: "left", label: "Left" },
                  { value: "center", label: "Centre" },
                  { value: "right", label: "Right" },
                ]}
              />
            </li>
            <li>{RESIZE} over it to resize it.</li>
            <li>Hide or show it from the Aru {TRAY}.</li>
          </ul>
        </>
      ),
    },
    {
      id: "hover",
      board: "HOVER TO OPEN",
      title: "Rest your mouse on it",
      body: (
        <>
          <p>Hold your pointer on the pill for a moment and a board drops down. Move away and it folds back up.</p>
          <div className={`tour-status ${opened ? "ok" : ""}`} role="status">
            {opened ? (
              <>
                <Check aria-hidden /> You opened it. That's the whole trick.
              </>
            ) : (
              <>
                <span className="tour-blink" aria-hidden /> Waiting for you to hover the notch…
              </>
            )}
          </div>
          <ul className="tour-tips">
            <li>
              <Pin aria-hidden /> Pin keeps the board open while you work in it.
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "panels",
      board: "PANELS",
      title: "The board has a panel for everything small",
      body: (
        <>
          <p>
            Switch with the icons along the bottom; point at More for the rest. <LayoutGrid aria-hidden className="tour-inline" /> Apps shows all {PANELS.length}, and pins your favourites to the bottom.
          </p>
          <ul className="tour-list">
            {FIRST.map(([id, what]) => {
              const p = panelById(id);
              return p && (
                <li key={id}>
                  <p.icon aria-hidden />
                  <b>{p.title}</b>
                  <span className="faint">{what}</span>
                </li>
              );
            })}
          </ul>
        </>
      ),
    },
    {
      id: "search",
      board: "SEARCH",
      title: hotkey ? `Press ${hotkey} to search anything` : "Search apps and commands from the board",
      body: (
        <>
          <p>
            {hotkey ? (
              <>
                From any app, press <kbd className="tour-kbd">{hotkey}</kbd> and the notch drops open as a search box.
              </>
            ) : (
              <>
                Click <Search aria-hidden className="tour-inline" /> on the board and the notch turns into a search box.
              </>
            )}{" "}
            Type an app's name to open it, or:
          </p>
          <ul className="tour-list tour-type">
            <li>
              <b>12*7</b>
              <span className="faint">does the sum; Enter copies it</span>
            </li>
            <li>
              <b>tea 5m</b>
              <span className="faint">starts a five minute timer</span>
            </li>
            <li>
              <b>note buy milk</b>
              <span className="faint">saves a note</span>
            </li>
            <li>
              <b>:fire</b>
              <span className="faint">finds an emoji</span>
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "start",
      board: "TRY IT",
      title: "Set up what you want, or just start",
      body: (
        <>
          <p>All of this is optional, and stays on {THIS_COMPUTER}. You can do it later too.</p>
          <ul className="tour-setup">
            <li>
              <Timer aria-hidden />
              <div className="grow">
                <b>Try a timer</b>
                <span className="faint">{trial == null ? "One minute, counted down on the notch." : "Running. Look up: the notch counts it down."}</span>
              </div>
              {trial == null ? (
                <button className="btn sm" onClick={() => void startTrial()}>
                  Start
                </button>
              ) : (
                <button className="btn sm" onClick={() => void api.timerAction(trial, "cancel").then(() => setTrial(null)).catch(() => setTrial(null))}>
                  Cancel it
                </button>
              )}
            </li>
            <li>
              <Inbox aria-hidden />
              <div className="grow">
                <b>Mail, calendar and money</b>
                <span className="faint">Gmail with Google, or iCloud, Yahoo and most other mail.</span>
              </div>
              <button className="btn sm" onClick={() => onClose("google")}>
                <GoogleG /> Sign in with Google
              </button>
              <button className="btn ghost sm" onClick={() => onClose(true)}>
                Other email
              </button>
            </li>
            {!here.length && (
              <li>
                <Bot aria-hidden />
                <div className="grow">
                  <b>Coding with Claude Code?</b>
                  <span className="faint">{claudeOn ? "Connected. The notch tells you when it needs you." : "Answer it from the notch, and see your limits."}</span>
                </div>
                {claudeOn ? <Check aria-hidden /> : <ConnectClaude onDone={() => setClaude(true)} />}
              </li>
            )}
          </ul>
          <p className="faint">Closing this window keeps Aru running. The gear on the board brings it back.</p>
        </>
      ),
    },
  ];

  const step = steps[i];
  const last = i === steps.length - 1;

  // Make the notch wave while it's the subject, until it has been opened.
  useEffect(() => {
    if (found.loading || opened || (step.id !== "notch" && step.id !== "hover")) return;
    const say = () => (step.id === "notch" ? wave("HI, I'M ARU", "Up here! Hover me to open") : wave("HOVER ME", "Rest the mouse here for a moment"));
    say();
    const id = window.setInterval(say, 6500);
    return () => window.clearInterval(id);
  }, [step.id, opened, found.loading]);

  useEffect(() => next.current?.focus(), [i, found.loading]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]");
      if (typing || e.defaultPrevented || e.isComposing || e.altKey || e.ctrlKey || e.metaKey) return;
      if (e.key === "Escape") onClose(false);
      else if (e.key === "ArrowRight" && !last) setI((n) => n + 1);
      else if (e.key === "ArrowLeft" && i > 0) setI((n) => n - 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [i, last, onClose]);

  // Which screen comes first depends on the agents here: a moment's look at
  // a few folders, so nothing changes under the pointer.
  if (found.loading) return null;

  return (
    <div className="tour-scrim">
      <section className="tour" role="dialog" aria-modal="true" aria-labelledby="tour-title">
        <header className="tour-head">
          <Led text={step.board} dot={3} label={step.board} className="grow" />
          <span className="tour-count num">
            {i + 1} / {steps.length}
          </span>
        </header>
        <div className="tour-body" key={step.id}>
          <h2 id="tour-title">{step.title}</h2>
          {step.body}
        </div>
        <footer className="tour-foot">
          <nav className="tour-dots" aria-label="Tour steps">
            {steps.map((s, n) => (
              <button key={s.id} className={n === i ? "on" : n < i ? "past" : ""} aria-label={`Step ${n + 1}: ${s.title}`} aria-current={n === i ? "step" : undefined} title={s.title} onClick={() => setI(n)} />
            ))}
          </nav>
          <span className="grow" />
          {!last && (
            <button className="btn ghost" onClick={() => onClose(false)}>
              Skip tour
            </button>
          )}
          {i > 0 && (
            <button className="btn" onClick={() => setI(i - 1)}>
              Back
            </button>
          )}
          {last ? (
            <button ref={next} className="btn primary" onClick={() => onClose(false)}>
              Done
            </button>
          ) : (
            <button ref={next} className="btn primary" onClick={() => setI(i + 1)}>
              Next
            </button>
          )}
        </footer>
      </section>
    </div>
  );
}

