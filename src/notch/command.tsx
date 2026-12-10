// The command bar: Alt+Space (or the search button on the board) opens the
// notch as one search box for apps, sums, timers, panels, quick actions,
// snippets, notes, clipboard history, emoji and the web.
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Hand,
  AppWindow,
  ArrowLeft,
  Calculator,
  ClipboardList,
  CornerDownLeft,
  Globe,
  Lock,
  Mic,
  Moon,
  Pause,
  Pipette,
  RefreshCw,
  Search,
  SkipBack,
  SkipForward,
  Smile,
  StickyNote,
  Sun,
  TextCursorInput,
  Timer as TimerIcon,
  Volume2,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errText, type Clip, type LauncherApp, type Note } from "../lib/api";
import { calc, formatCalc } from "../lib/calc";
import { isUrl } from "../lib/format";
import { emojiScore, fuzzy, fuzzyAny, looksLikeDomain, parseTimer } from "../lib/fuzzy";
import { useJsonSetting, useSettings } from "../lib/hooks";
import { useNotch } from "./data";
import { PANELS } from "./panels";
import { IS_MAC } from "../lib/platform";

export type CommandItem = {
  id: string;
  title: string;
  /** Shown faint after the title. */
  sub?: string;
  /** What it is, on the right: "App", "Panel", "Copy"... */
  kind: string;
  icon: LucideIcon | { img: string | null };
  score: number;
  run: () => unknown;
};

type Snippet = { trigger: string; text: string };
type Emoji = { unicode: string; label: string; tags?: string[] };
type Usage = Record<string, { n: number; at: number }>;

/** Panels by other names people type. */
const PANEL_WORDS: Record<string, string[]> = {
  media: ["music", "spotify", "player", "song"],
  volume: ["sound", "mixer", "audio"],
  ai: ["claude", "codex", "limits", "tokens"],
  controls: ["awake", "dark mode", "lock"],
  stats: ["cpu", "memory", "ram", "battery", "network"],
  screentime: ["usage", "apps today"],
  converter: ["png", "jpg", "webp", "resize"],
  color: ["colour", "eyedropper", "hex"],
  message: ["led", "status", "away"],
  scratch: ["text", "jot"],
  timers: ["pomodoro", "focus", "stopwatch", "water"],
};

const ENGINES: Record<string, { label: string; url: string }> = {
  google: { label: "Google", url: "https://www.google.com/search?q=" },
  ddg: { label: "DuckDuckGo", url: "https://duckduckgo.com/?q=" },
  perplexity: { label: "Perplexity", url: "https://www.perplexity.ai/search?q=" },
  youtube: { label: "YouTube", url: "https://www.youtube.com/results?search_query=" },
  github: { label: "GitHub", url: "https://github.com/search?q=" },
};
/** "yt cats", "gh tauri"... */
const BANGS: Record<string, string> = { g: "google", ddg: "ddg", p: "perplexity", yt: "youtube", gh: "github" };

const icons = new Map<string, string | null>();

/** Frecency: how often and how lately something was picked. */
function boost(u: Usage | undefined, id: string, now: number): number {
  const e = u?.[id];
  if (!e) return 0;
  const days = (now - e.at) / 86_400_000;
  return Math.min(120, Math.log2(1 + e.n) * 30) * (days < 1 ? 1 : days < 7 ? 0.7 : 0.4);
}

export function CommandBar(props: {
  onClose: (refocus: boolean) => void;
  onPanel: (id: string) => void;
  onPickColor: () => void;
  flash: (title: string, body: string) => void;
}) {
  const { agents } = useNotch();
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const [apps, setApps] = useState<LauncherApp[]>([]);
  const [clips, setClips] = useState<Clip[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  const [emoji, setEmoji] = useState<Emoji[] | null>(null);
  const [, setIconTick] = useState(0);
  const [snippets] = useJsonSetting<Snippet[]>("snippets.items", []);
  const [usage, setUsage] = useJsonSetting<Usage>("command.usage", {});
  const { s } = useSettings();
  const engine = s["command.engine"] || "google";
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);

  useEffect(() => {
    api.launcherApps().then(setApps).catch((e) => setErr(errText(e)));
    api.clipHistory().then(setClips).catch(() => {});
    api.notes().then(setNotes).catch(() => {});
    const id = window.requestAnimationFrame(() => input.current?.focus());
    return () => window.cancelAnimationFrame(id);
  }, []);
  // Emoji load on first ":" so opening the bar stays instant.
  useEffect(() => {
    if (q.startsWith(":") && !emoji) void import("emojibase-data/en/compact.json").then((m) => setEmoji(m.default as Emoji[]));
  }, [q, emoji]);

  const done = (title?: string, body = "") => {
    props.onClose(true);
    if (title) props.flash(title, body);
  };
  const copy = (text: string, what: string) =>
    api
      .clipCopy(text)
      .then(() => done("Copied", what))
      .catch((e) => setErr(errText(e)));
  const remember = (id: string) => {
    const now = Date.now();
    const next: Usage = { ...usage, [id]: { n: (usage[id]?.n ?? 0) + 1, at: now } };
    // Keep the 200 most recent.
    const keys = Object.keys(next).sort((a, b) => next[b].at - next[a].at);
    void setUsage(Object.fromEntries(keys.slice(0, 200).map((k) => [k, next[k]])));
  };

  const items = useMemo<CommandItem[]>(() => {
    const now = Date.now();
    const text = q.trim();
    const out: CommandItem[] = [];
    const push = (it: CommandItem) => out.push({ ...it, score: it.score + boost(usage, it.id, now) });

    // Emoji: ":fire"
    if (text.startsWith(":")) {
      const t = text.slice(1).toLowerCase();
      const found = t ? (emoji ?? []).map((e) => ({ e, s: emojiScore(e, t) })).filter((x) => x.s > 0) : [];
      // Best match first: ":fire" is 🔥, not "heart on fire".
      found.sort((a, b) => b.s - a.s || a.e.label.length - b.e.label.length);
      for (const { e, s } of found.slice(0, 30)) {
        push({ id: `emoji:${e.unicode}`, title: `${e.unicode}  ${e.label}`, kind: "Emoji", icon: Smile, score: 600 + s, run: () => copy(e.unicode, e.label) });
      }
      return out.sort((a, b) => b.score - a.score);
    }

    const sum = calc(text);
    if (sum != null) {
      const shown = formatCalc(sum);
      push({ id: "calc", title: `= ${shown}`, sub: text, kind: "Copy answer", icon: Calculator, score: 3000, run: () => copy(String(Number(sum.toPrecision(12))), `${text} = ${shown}`) });
    }
    const timer = parseTimer(text);
    if (timer) {
      const mins = timer.secs >= 60 ? `${Math.round((timer.secs / 60) * 10) / 10} min` : `${timer.secs} s`;
      push({
        id: "timer",
        title: `Start a ${mins} timer`,
        sub: timer.label || undefined,
        kind: "Timer",
        icon: TimerIcon,
        score: 2900,
        run: () =>
          api
            .timerStart(timer.label || "Timer", "timer", timer.secs)
            .then(() => done("Timer started", `${mins}${timer.label ? ` · ${timer.label}` : ""}`))
            .catch((e) => setErr(errText(e))),
      });
    }
    if (isUrl(text) || looksLikeDomain(text)) {
      const url = /^https?:\/\//i.test(text) ? text : `https://${text}`;
      push({ id: "url", title: `Open ${text}`, kind: "Link", icon: Globe, score: 2800, run: () => void openUrl(url).then(() => done()) });
    }
    const note = /^note\s+(.+)/i.exec(text);
    if (note) {
      push({
        id: "note",
        title: `Save note: ${note[1]}`,
        kind: "Note",
        icon: StickyNote,
        score: 2700,
        run: () =>
          api
            .noteSave(null, note[1], false)
            .then(() => done("Note saved", note[1]))
            .catch((e) => setErr(errText(e))),
      });
    }

    for (const a of apps) {
      const s = text ? fuzzy(text, a.name) : null;
      if (s != null) push({ id: `app:${a.id}`, title: a.name, kind: "App", icon: { img: icons.get(a.id) ?? null }, score: s + 60, run: () => launch(a) });
    }
    for (const p of PANELS) {
      const s = text ? fuzzyAny(text, [p.title, ...(PANEL_WORDS[p.id] ?? [])]) : null;
      if (s != null) push({ id: `panel:${p.id}`, title: p.title, kind: "Panel", icon: p.icon, score: s + 40, run: () => props.onPanel(p.id) });
    }
    for (const a of actions()) {
      const s = text ? fuzzyAny(text, [a.title, ...a.words]) : null;
      if (s != null) push({ id: a.id, title: a.title, kind: "Command", icon: a.icon, score: s + 40, run: a.run });
    }
    if (text.length >= 2) {
      for (const sn of snippets) {
        const s = fuzzyAny(text, [sn.trigger, sn.text]);
        if (s != null) push({ id: `snip:${sn.trigger}`, title: sn.trigger, sub: sn.text.slice(0, 80), kind: "Snippet", icon: TextCursorInput, score: s + 20, run: () => copy(sn.text, sn.trigger) });
      }
      const low = text.toLowerCase();
      for (const n of notes.filter((n) => n.body.toLowerCase().includes(low)).slice(0, 5)) {
        push({ id: `note:${n.id}`, title: n.body.split("\n")[0].slice(0, 90), kind: "Note", icon: StickyNote, score: 250, run: () => props.onPanel("notes") });
      }
      for (const c of clips.filter((c) => c.text.toLowerCase().includes(low)).slice(0, 5)) {
        push({ id: `clip:${c.id}`, title: c.text.replace(/\s+/g, " ").slice(0, 90), kind: "Copy", icon: ClipboardList, score: 200, run: () => copy(c.text, "From your clipboard history") });
      }
    }
    // The web is always last, so Enter on an unmatched query searches it.
    if (text) {
      const bang = /^(\w+)\s+(.+)/.exec(text);
      const e = bang && BANGS[bang[1].toLowerCase()] ? ENGINES[BANGS[bang[1].toLowerCase()]] : ENGINES[engine] ?? ENGINES.google;
      const query = bang && BANGS[bang[1].toLowerCase()] ? bang[2] : text;
      push({ id: "web", title: `Search ${e.label} for “${query}”`, kind: "Web", icon: Search, score: -1000, run: () => void openUrl(e.url + encodeURIComponent(query)).then(() => done()) });
    }

    if (!text) {
      // An agent waiting on you comes first.
      for (const a of agents.filter((x) => x.state === "waiting")) {
        push({ id: `agent:${a.id}`, title: `${a.project} needs you`, sub: a.ask?.detail || a.note || undefined, kind: "Agent", icon: Hand, score: 5000, run: () => props.onPanel("agents") });
      }
      // Nothing typed: the apps and commands used most, then a few starters.
      const recent = Object.entries(usage)
        .sort((a, b) => boost(usage, b[0], now) - boost(usage, a[0], now))
        .map(([id]) => id);
      for (const id of recent) {
        if (out.length >= 6) break;
        const app = id.startsWith("app:") ? apps.find((a) => `app:${a.id}` === id) : null;
        if (app) push({ id, title: app.name, kind: "App", icon: { img: icons.get(app.id) ?? null }, score: 100, run: () => launch(app) });
        const act = actions().find((a) => a.id === id);
        if (act) push({ id, title: act.title, kind: "Command", icon: act.icon, score: 100, run: act.run });
        const p = id.startsWith("panel:") ? PANELS.find((x) => `panel:${x.id}` === id) : null;
        if (p) push({ id, title: p.title, kind: "Panel", icon: p.icon, score: 100, run: () => props.onPanel(p.id) });
      }
    }
    return out.sort((a, b) => b.score - a.score).slice(0, 40);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q, apps, clips, notes, snippets, usage, emoji, engine, agents]);

  function launch(a: LauncherApp) {
    api
      .launcherOpen(a.id)
      .then(() => done())
      .catch((e) => setErr(errText(e)));
  }

  function actions(): { id: string; title: string; words: string[]; icon: LucideIcon; run: () => unknown }[] {
    const go = (view: string) => () => void api.openMain(view).then(() => done());
    const quiet = (p: Promise<unknown>, title: string, body = "") => void p.then(() => done(title, body)).catch((e) => setErr(errText(e)));
    return [
      { id: "act:lock", title: "Lock PC", words: ["lock screen"], icon: Lock, run: () => quiet(api.lockPc(), "") },
      { id: "act:awake1h", title: "Keep awake for 1 hour", words: ["caffeine", "no sleep", "awake"], icon: Zap, run: () => quiet(api.awakeSet(60), "Keeping awake", "For 1 hour") },
      { id: "act:awakeoff", title: "Let the PC sleep again", words: ["awake off", "sleep"], icon: Zap, run: () => quiet(api.awakeSet(0), "Keep awake off") },
      { id: "act:dark", title: "Dark mode", words: ["theme", "night"], icon: Moon, run: () => quiet(api.darkModeSet(true), "Dark mode on") },
      { id: "act:light", title: "Light mode", words: ["theme", "day"], icon: Sun, run: () => quiet(api.darkModeSet(false), "Light mode on") },
      { id: "act:play", title: "Play / pause music", words: ["pause", "play", "music", "spotify"], icon: Pause, run: () => quiet(api.mediaControl("toggle"), "") },
      { id: "act:next", title: "Next track", words: ["skip", "music"], icon: SkipForward, run: () => quiet(api.mediaControl("next"), "") },
      { id: "act:prev", title: "Previous track", words: ["back", "music"], icon: SkipBack, run: () => quiet(api.mediaControl("prev"), "") },
      { id: "act:mute", title: "Mute sound", words: ["volume", "silence"], icon: Volume2, run: () => quiet(api.setMasterMute(true), "Sound muted") },
      { id: "act:unmute", title: "Unmute sound", words: ["volume"], icon: Volume2, run: () => quiet(api.setMasterMute(false), "Sound on") },
      { id: "act:micmute", title: "Mute microphone", words: ["mic off"], icon: Mic, run: () => quiet(api.setMicMute(true), "Mic muted") },
      { id: "act:micunmute", title: "Unmute microphone", words: ["mic on"], icon: Mic, run: () => quiet(api.setMicMute(false), "Mic on") },
      { id: "act:color", title: "Pick a colour from the screen", words: ["eyedropper", "colour picker", "color picker", "hex"], icon: Pipette, run: () => props.onPickColor() },
      { id: "act:inbox", title: "Open Inbox", words: ["mail", "email", "gmail"], icon: AppWindow, run: go("inbox") },
      { id: "act:calendar", title: "Open Calendar", words: ["meetings", "events", "week"], icon: AppWindow, run: go("calendar") },
      { id: "act:money", title: "Open Money", words: ["spending", "income", "subscriptions"], icon: AppWindow, run: go("money") },
      { id: "act:usage", title: "Open AI usage", words: ["claude", "codex", "tokens"], icon: AppWindow, run: go("usage") },
      { id: "act:vault", title: "Open Vault", words: ["obsidian", "notes"], icon: AppWindow, run: go("vault") },
      { id: "act:settings", title: "Open Aru settings", words: ["preferences", "options"], icon: AppWindow, run: go("settings") },
      {
        id: "act:update",
        title: "Check for Aru updates",
        words: ["update", "version"],
        icon: RefreshCw,
        run: () =>
          void api
            .updateCheck()
            .then((s) => done(s.ready || s.manual ? `Aru v${s.ready ?? s.manual?.version} is out` : "Aru is up to date", s.ready ? "Click the version on the board to update" : `v${s.current}`))
            .catch((e) => setErr(errText(e))),
      },
    ];
  }

  // Load icons for the apps on screen.
  useEffect(() => {
    let live = true;
    const want = items.filter((i) => i.id.startsWith("app:")).map((i) => i.id.slice(4)).filter((id) => !icons.has(id)).slice(0, 12);
    for (const id of want) {
      icons.set(id, null);
      void api
        .launcherIcon(id)
        .then((img) => {
          icons.set(id, img);
          if (live) setIconTick((t) => t + 1);
        })
        .catch(() => {});
    }
    return () => {
      live = false;
    };
  }, [items]);

  useEffect(() => setSel(0), [q]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  const run = (it: CommandItem | undefined) => {
    if (!it) return;
    setErr(null);
    remember(it.id);
    it.run();
  };

  return (
    <div className="cmd">
      <header className="cmd-head">
        <Search aria-hidden />
        <input
          ref={input}
          className="cmd-input"
          value={q}
          placeholder="Search apps, do a sum, 25m timer, :emoji, note …"
          aria-label="Command bar"
          aria-controls="cmd-list"
          aria-activedescendant={items[sel] ? `cmd-${sel}` : undefined}
          spellCheck={false}
          autoFocus
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setSel((s) => Math.max(0, Math.min(items.length - 1, s + 1)));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setSel((s) => Math.max(0, s - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              run(items[Math.min(sel, items.length - 1)]);
            } else if (e.key === "Escape") {
              e.preventDefault();
              if (q) setQ("");
              else props.onClose(true);
            }
          }}
        />
        <kbd className="cmd-key">Esc</kbd>
      </header>
      {err && <p className="cmd-err">{err}</p>}
      <ul className="cmd-list" id="cmd-list" role="listbox" ref={list} aria-label="Results">
        {items.map((it, i) => {
          const Icon = "img" in it.icon ? null : it.icon;
          const img = "img" in it.icon ? (icons.get(it.id.slice(4)) ?? it.icon.img) : null;
          return (
            <li
              key={it.id}
              id={`cmd-${i}`}
              data-i={i}
              role="option"
              aria-selected={i === sel}
              className={`cmd-row ${i === sel ? "on" : ""}`}
              onMouseMove={() => i !== sel && setSel(i)}
              onClick={() => run(it)}
            >
              <span className="cmd-icon">{Icon ? <Icon aria-hidden /> : img ? <img src={img} alt="" /> : <AppWindow aria-hidden />}</span>
              <span className="cmd-title truncate">
                {it.title}
                {it.sub && <span className="cmd-sub"> {it.sub}</span>}
              </span>
              <span className="cmd-kind">{it.kind}</span>
              {i === sel && <CornerDownLeft className="cmd-enter" aria-hidden />}
            </li>
          );
        })}
        {items.length === 0 && (
          <li className="cmd-empty">
            {q ? "Nothing matches." : "Type to search apps and commands. Try 12*7, 15% of 80, tea 5m, :fire, note buy milk, yt lofi."}
          </li>
        )}
      </ul>
      <footer className="cmd-foot">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> move
        </span>
        <span>
          <kbd>Enter</kbd> open
        </span>
        <span className="grow" />
        <span>{apps.length ? `${apps.length} apps` : "Loading apps…"}</span>
      </footer>
    </div>
  );
}

/** Back to the search box from a panel opened through the command bar. */
export function BackToSearch({ onBack }: { onBack: () => void }) {
  return (
    <button className="icon-btn" onClick={onBack} aria-label="Back to search" title="Back to search (Esc)">
      <ArrowLeft />
    </button>
  );
}

const MAC_KEYS: Record<string, string> = { ctrl: "Control", alt: "Option", win: "Command", shift: "Shift" };

/** "ctrl+alt+space" -> "Ctrl+Alt+Space" (on a Mac, "Control+Option+Space"). */
export const prettyHotkey = (h: string) =>
  h
    .split("+")
    .map((p) => (IS_MAC && MAC_KEYS[p]) || (p === "win" ? "Win" : p.charAt(0).toUpperCase() + p.slice(1)))
    .join("+");
