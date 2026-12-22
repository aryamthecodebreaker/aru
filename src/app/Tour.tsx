import { emit } from "@tauri-apps/api/event";
import {
  ArrowUp,
  Bot,
  CalendarDays,
  Check,
  ClipboardList,
  Gauge,
  House,
  IndianRupee,
  Inbox,
  LayoutGrid,
  Music,
  NotebookPen,
  PackageOpen,
  Pin,
  Pipette,
  Search,
  Settings,
  StickyNote,
  Timer,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { createStore } from "../lib/store";
import { prettyHotkey } from "../notch/command";
import { Led } from "../ui/Led";

/** Open from anywhere (Settings has "Show the tour again"). */
export const tourOpen = createStore(false);

export const TOUR_DONE = "tour.done";

const mac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);
const TRAY = mac ? "menu bar icon" : "tray icon";
const RESIZE = mac ? "Hold Control or Option and scroll" : "Hold Ctrl and scroll";

type Step = { id: string; board: string; title: string; body: ReactNode };

/** Pokes the notch so it shows a short LED message, as if it's waving. */
const wave = (title: string, body: string) => void emit("notch:alert", { kind: "tour", title, body, art: null }).catch(() => {});

const PANELS: [LucideIcon, string, string][] = [
  [House, "Home", "Your day at a glance"],
  [Bot, "Agents", "Claude Code, Codex, Antigravity, T3 Code, ZCode: working, waiting on you, done"],
  [Music, "Now playing", "Controls for whatever is playing"],
  [Timer, "Timers", "Countdowns, focus blocks, water"],
  [ClipboardList, "Clipboard", "Everything you copied lately"],
  [PackageOpen, "Shelf", "Drop files on the notch to keep them handy"],
  [StickyNote, "Notes", "Scratchpad, notes and snippets"],
  [Pipette, "Colour picker", "Grab any colour on screen"],
  [Gauge, "AI usage", "Claude and Codex limits"],
];

const VIEWS: [LucideIcon, string, string][] = [
  [Inbox, "Inbox", "All your mail in one list"],
  [CalendarDays, "Calendar", "Your week, from any calendar link"],
  [IndianRupee, "Money", "Spending, read from bank emails"],
  [Gauge, "AI usage", "How much of your AI plans you've used"],
  [NotebookPen, "Vault", "Your Obsidian notes"],
  [Settings, "Settings", "Notch position, alerts, accounts"],
];

/**
 * First-run tour: a small departure board over the main window that points
 * at the notch, waits for one hover, shows the panels and this window, and
 * ends on optional first things to try (a timer, Agents, email). Skip and
 * Esc just close it; email setup opens only when asked for.
 */
export function Tour({ onClose }: { onClose: (setup?: boolean) => void }) {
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
  const [hotkey, setHotkey] = useState<string | null>(null);
  useEffect(() => {
    api
      .commandStatus()
      .then((c) => setHotkey(c.active ? prettyHotkey(c.active) : null))
      .catch(() => {});
  }, []);

  const steps: Step[] = [
    {
      id: "welcome",
      board: "WELCOME",
      title: "Aru lives at the top of your screen",
      body: (
        <p>
          Aru is a small notch that hangs from the top edge of your screen. Glance at it for the time, weather, your next meeting and what's playing. Hover it for quick
          tools. This window holds the bigger things. The tour takes under a minute.
        </p>
      ),
    },
    {
      id: "notch",
      board: "LOOK UP",
      title: "That black pill at the top is the notch",
      body: (
        <>
          <p className="tour-up">
            <ArrowUp aria-hidden /> It's waving at you right now. It flips through the time, weather, battery and what's next on its own.
          </p>
          <ul className="tour-tips">
            <li>Drag it along the top edge to move it.</li>
            <li>{RESIZE} over it to resize it.</li>
            <li>Hide or show it from the Aru {TRAY}.</li>
          </ul>
        </>
      ),
    },
    {
      id: "hover",
      board: "HOVER TO OPEN",
      title: "Rest your mouse on the notch",
      body: (
        <>
          <p>Move your pointer onto the pill and hold it there for a moment. A board drops down. Move away and it folds back up.</p>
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
            <li>
              <LayoutGrid aria-hidden /> Apps shows every panel at once.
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
          <p>Switch panels from the dock along the bottom of the board. A few to start with:</p>
          <List rows={PANELS} />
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
            Type to open an app, do a sum, start a timer or jump to a panel. Esc closes it.
          </p>
          <ul className="tour-tips">
            <li>12*7 or 15% of 80 gives the answer; Enter copies it.</li>
            <li>tea 5m starts a five minute timer.</li>
            <li>:fire finds an emoji, note buy milk saves a note.</li>
          </ul>
        </>
      ),
    },
    {
      id: "window",
      board: "THIS WINDOW",
      title: "This window is for the bigger things",
      body: (
        <>
          <List rows={VIEWS} />
          <p className="faint">
            Open it from the Aru {TRAY} or the gear on the board. Closing it keeps Aru running.
          </p>
        </>
      ),
    },
    {
      id: "start",
      board: "TRY IT",
      title: "Try one thing, or just start",
      body: (
        <>
          <p>Everything you've seen works without an account. Pick something to try now, or press Done. You can do any of these later.</p>
          <div className="tour-try">
            {trial == null ? (
              <button className="btn" onClick={() => void startTrial()}>
                <Timer aria-hidden /> Start a 1-minute timer
              </button>
            ) : (
              <div className="tour-status ok" role="status">
                <Check aria-hidden /> Running. Look up: the notch counts it down, and it lives in the Timers panel.{" "}
                <button className="btn ghost sm" onClick={() => void api.timerAction(trial, "cancel").then(() => setTrial(null)).catch(() => setTrial(null))}>
                  Cancel it
                </button>
              </div>
            )}
          </div>
          <ul className="tour-tips">
            <li>
              <Bot aria-hidden /> Coding with Claude Code, Codex or another agent app? Hover the notch and open Agents to see your sessions.
            </li>
            <li>
              <Inbox aria-hidden /> Want mail, calendar and money on the board? Connect email: Gmail signs in with Google, other mail uses an app password. It stays on
              this computer. Later: Settings, Email accounts.
            </li>
          </ul>
        </>
      ),
    },
  ];

  const step = steps[i];
  const last = i === steps.length - 1;

  // Make the notch wave while it's the subject.
  useEffect(() => {
    if (step.id !== "notch" && step.id !== "hover") return;
    const say = () => (step.id === "notch" ? wave("HI, I'M ARU", "Up here! Hover me to open") : wave("HOVER ME", "Rest the mouse here for a moment"));
    say();
    const id = window.setInterval(say, 6500);
    return () => window.clearInterval(id);
  }, [step.id]);

  useEffect(() => next.current?.focus(), [i]);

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
            <>
              <button className="btn" onClick={() => onClose(true)}>
                Connect email
              </button>
              <button ref={next} className="btn primary" onClick={() => onClose(false)}>
                Done
              </button>
            </>
          ) : (
            <button ref={next} className="btn primary" onClick={() => setI(i + 1)}>
              {i === 0 ? "Show me" : "Next"}
            </button>
          )}
        </footer>
      </section>
    </div>
  );
}

function List({ rows }: { rows: [LucideIcon, string, string][] }) {
  return (
    <ul className="tour-list">
      {rows.map(([Icon, name, what]) => (
        <li key={name}>
          <Icon aria-hidden />
          <b>{name}</b>
          <span className="faint">{what}</span>
        </li>
      ))}
    </ul>
  );
}
