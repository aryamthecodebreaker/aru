// The command bar: Alt+Space (or the search button on the board) opens the
// notch as one search box for apps, sums, timers, panels, quick actions,
// snippets, notes, clipboard history, emoji and the web.
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Hand,
  AppWindow,
  ArrowLeft,
  ArrowRightLeft,
  Calculator,
  Clock,
  Eye,
  EyeOff,
  Languages,
  ClipboardList,
  CornerDownLeft,
  Globe,
  Lock,
  Mail,
  Mic,
  Monitor,
  Moon,
  Pause,
  Pin,
  ScanText,
  Pipette,
  Type,
  RefreshCw,
  Search,
  SkipBack,
  SkipForward,
  Smile,
  StickyNote,
  Sun,
  TextCursorInput,
  Timer as TimerIcon,
  Video,
  Cloud,
  VenetianMask,
  Volume2,
  Zap,
  type IconType,
} from "../ui/icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { agentLabel, api, errText, type ChromeProfile, type Clip, type LauncherApp, type Note, type ScreensInfo } from "../lib/api";
import { INCOGNITO, openInChrome } from "./chrome";
import { evaluate, formatCalc } from "../lib/calc";
import { convert, homeCurrency, parseConvert, zoneAnswer, type Rates } from "../lib/convert";
import { joinableCalls, revalidate, type Call } from "../lib/calls";
import { parseTranslate } from "../lib/translate";
import { relative, time } from "../lib/format";
import { isUrl } from "../lib/format";
import { drawable, useEmoji } from "../lib/emoji";
import { searchEmoji } from "../lib/emoji-search";
import { askedFor, dropGuesses, fuzzyAny, fuzzyWords, looksLikeDomain, parseTimer } from "../lib/fuzzy";
import { useJsonSetting, useNow, useSettings } from "../lib/hooks";
import { useFeatures } from "../lib/features";
import { useNotch } from "./data";
import { NO_PICK, reconcile, selectedIndex, step, type Pick } from "./cmdselect";
import { PANELS } from "./panels";
import { TOOLS } from "./tools";
import { toolScore } from "./tools/search";
import { cloudDraft, titleOf } from "./tools/cloud-tasks";
import { openTool, runsHere } from "./tools/types";
import { pinFront } from "./tools/pin-on-top";
import { grabText } from "./tools/text-grab";
import { SHARE_HIDE_KEY } from "../lib/share";
import { IS_LINUX, IS_MAC, LINUX_CAN, THIS_COMPUTER } from "../lib/platform";

export type CommandItem = {
  id: string;
  title: string;
  /** Shown faint after the title. */
  sub?: string;
  /** What it is, on the right: "App", "Panel", "Copy"... */
  kind: string;
  icon: IconType | { img: string | null };
  score: number;
  /** How well the typed text fits (lib/fuzzy), for items found by their name. */
  match?: number;
  run: () => unknown;
};

type Snippet = { trigger: string; text: string };
type Usage = Record<string, { n: number; at: number }>;

/** Panels by other names people type. */
/** What Enter does to each kind of row, for the footer; anything else opens. */
const ENTER_DOES: Record<string, string> = {
  "Copy answer": "copy",
  "Copy time": "copy",
  Emoji: "copy",
  Snippet: "copy",
  Copy: "copy",
  Timer: "start",
  Command: "run",
  Web: "search",
  Meeting: "join",
};

/** "9:00 AM London =" is written to go before its answer; after it, it reads
 *  "= 9:00 AM London". */
const equals = (sub: string) => sub.replace(/^(.*?) =(.*)$/, "= $1$2");

const PANEL_WORDS: Record<string, string[]> = {
  home: ["dashboard", "overview"],
  agents: ["coding agents", "agent sessions", "aru judge", "permissions"],
  cloud: ["claude cloud", "cloud agent", "claude code", "send task", "background agent", "remote agent", "prompt"],
  news: ["rss", "headlines", "feeds"],
  notifs: ["alerts", "toasts", "notification centre", "action center"],
  mail: ["unread mail", "email inbox"],
  calendar: ["agenda", "upcoming meetings"],
  money: ["receipts", "spending", "subscriptions"],
  clipboard: ["copied text", "copy history"],
  downloads: ["downloaded files", "recent downloads"],
  shelf: ["park files", "file shelf"],
  weather: ["forecast", "temperature"],
  links: ["saved sites", "bookmarks"],
  emoji: ["smileys", "emoticons"],
  sounds: ["ambient sounds", "white noise", "focus sounds", "rain"],
  notes: ["sticky notes", "pinned notes", "new note", "add note", "todo", "to do"],
  snippets: ["text expansion", "text shortcuts"],
  media: ["music", "spotify", "player", "song", "playback", "lyrics"],
  volume: ["sound", "mixer", "audio", "microphone"],
  ai: ["claude", "codex", "limits", "tokens", "quota"],
  // Not "lock", "awake" or "dark mode": typing those should run the
  // command (Lock PC, Keep awake, Dark mode), not open this panel.
  controls: ["quick settings", "toggles", "system controls"],
  stats: ["stats", "cpu", "memory", "ram", "battery", "bluetooth battery", "network", "task manager", "running processes", "startup apps"],
  ticket: ["day ticket", "my day", "share my day", "recap", "summary"],
  running: ["background programs", "spyware", "virus", "what is using my camera", "what is using my mic", "startup programs", "scheduled tasks", "services"],
  screentime: ["usage", "apps today", "app activity"],
  converter: ["png", "jpg", "webp", "resize", "convert images"],
  color: ["colour", "eyedropper", "hex", "rgb"],
  font: ["typeface", "what font", "whatfont", "identify font"],
  message: ["led", "status", "away", "ticker message"],
  scratch: ["text", "jot", "scratch pad"],
  timers: ["pomodoro", "focus", "stopwatch", "water", "hydration", "countdown", "reminder", "remind me", "alarm"],
  tools: ["power tools", "powertoys", "utilities", "toolbox"],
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

/** Shown with nothing typed, after what this person uses most. */
/** Commands for things Aru can't do on Linux yet (the panels and tools hide there too). */
const NOT_ON_LINUX = ["act:font", ...(LINUX_CAN.screen ? [] : ["act:color", "act:grabtext"])];
const STARTERS = ["panel:clipboard", "panel:timers", "act:grabtext", "act:color", "act:awake1h", "act:inbox", "act:lock"];
const EMPTY_ROWS = 8;

// Kept between openings, so the bar can search apps from the first key; each
// opening refreshes them.
let knownApps: LauncherApp[] = [];
let knownChrome: ChromeProfile[] | null = null;

const icons = new Map<string, string | null>();

/** Frecency: how often and how lately something was picked. */
function boost(u: Usage | undefined, id: string, now: number): number {
  const e = u?.[id];
  if (!e) return 0;
  const days = (now - e.at) / 86_400_000;
  return Math.min(120, Math.log2(1 + e.n) * 30) * (days < 1 ? 1 : days < 7 ? 0.7 : 0.4);
}

/** Examples the command bar shows one at a time, so people find what it can do. */
const TRY = ["lock", "gmail", "5 usd in inr", "tea 5m", "15% of 80", "sin(30 deg)", ":fire", "note buy milk", "dark mode", "what font", "colour picker", "keep awake", "time in tokyo", "india to usa", "translate hello to hindi", "cloud fix the login bug", "join", "yt lofi"];

/** A stable DOM id for a result, so the active option a screen reader
 * follows stays the same item when the list around it changes. */
const optionId = (id: string) => `cmd-opt-${id.replace(/[^A-Za-z0-9_-]/g, (c) => `_${c.charCodeAt(0).toString(16)}`)}`;

export function CommandBar(props: {
  onClose: (refocus: boolean) => void;
  onPanel: (id: string) => void;
  onPickColor: () => void;
  onPickFont: () => void;
  flash: (title: string, body: string) => void;
}) {
  const { agents, events, accounts } = useNotch();
  const [q, setQuery] = useState("");
  // Commands nobody knows about don't exist: rotate one example at a time
  // through the placeholder and the footer while the box is empty.
  const [tip, setTip] = useState(() => Math.floor(Math.random() * TRY.length));
  useEffect(() => {
    if (q) return;
    const t = window.setInterval(() => setTip((n) => (n + 1) % TRY.length), 3500);
    return () => window.clearInterval(t);
  }, [q]);
  // Currency rates load the first time a money conversion is typed.
  const [rates, setRates] = useState<Rates | null>(null);
  const [ratesErr, setRatesErr] = useState(false);
  const wantsRates = !rates && !ratesErr && parseConvert(q)?.kind === "money";
  useEffect(() => {
    if (!wantsRates) return;
    api
      .fxRates()
      .then((r) => (r ? setRates(r) : setRatesErr(true)))
      .catch(() => setRatesErr(true));
  }, [wantsRates]);
  const [pick, setPick] = useState<Pick>(NO_PICK);
  const [notice, setNotice] = useState("");
  // The row whose action is running; remembered for ranking only if it worked.
  const pending = useRef<string | null>(null);
  // A call can come into range while the bar is open: re-list every 30 s.
  const tick = useNow(30_000);
  const [err, setErr] = useState<string | null>(null);
  const [apps, setApps] = useState(knownApps);
  const [chrome, setChrome] = useState(knownChrome);
  const [clips, setClips] = useState<Clip[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  // Only once a ":" is typed, so opening the bar stays instant.
  const emoji = useEmoji(q.startsWith(":"));
  const [awake, setAwake] = useState(false);
  const [screens, setScreens] = useState<ScreensInfo | null>(null);
  const [, setIconTick] = useState(0);
  const [snippets] = useJsonSetting<Snippet[]>("snippets.items", []);
  const [usage, setUsage] = useJsonSetting<Usage>("command.usage", {});
  const usageRef = useRef(usage);
  usageRef.current = usage;
  const { s, set } = useSettings();
  const features = useFeatures();
  const engine = s["command.engine"] || "google";
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);

  useEffect(() => {
    api.launcherApps().then((list) => setApps((knownApps = list))).catch((e) => setErr(errText(e)));
    api.chromeProfiles().then((list) => setChrome((knownChrome = list))).catch(() => {});
    api.clipHistory().then(setClips).catch(() => {});
    api.notes().then(setNotes).catch(() => {});
    api.screensInfo().then(setScreens).catch(() => {});
    api.awakeGet().then((mins) => setAwake(mins !== 0)).catch(() => {});
    const id = window.requestAnimationFrame(() => input.current?.focus());
    return () => window.cancelAnimationFrame(id);
  }, []);

  const done = (title?: string, body = "") => {
    if (pending.current) remember(pending.current);
    pending.current = null;
    props.onClose(true);
    if (title) props.flash(title, body);
  };
  const copy = (text: string, what: string) =>
    api
      .clipCopy(text)
      .then(() => done("Copied", what))
      .catch((e) => fail(e));
  const fail = (e: unknown) => {
    // A failed launch must not keep promoting an unusable target.
    pending.current = null;
    setErr(errText(e));
  };
  // Opened only after checking the call against fresh events: it may have
  // moved, ended or changed link since the bar listed it.
  const joinCall = async (call: Call) => {
    const fresh = await api.calendarUpcoming().catch(() => null);
    const r = fresh ? revalidate(call, fresh, Date.now()) : { call };
    if ("gone" in r) fail(r.gone);
    else await openUrl(r.call.url).then(() => done(), fail);
  };
  const remember = (id: string) => {
    const now = Date.now();
    const current = usageRef.current;
    const next: Usage = { ...current, [id]: { n: (current[id]?.n ?? 0) + 1, at: now } };
    // Keep the 200 most recent.
    const keys = Object.keys(next).sort((a, b) => next[b].at - next[a].at);
    const kept = Object.fromEntries(keys.slice(0, 200).map((k) => [k, next[k]]));
    usageRef.current = kept;
    void setUsage(kept);
  };

  const asked = useMemo(() => evaluate(q), [q]);
  // A sum with no answer, such as 1/0, says why above the results. It is not
  // a result itself, so Enter still searches the web for it.
  const problem = asked && "problem" in asked ? asked.problem : "";

  const items = useMemo<CommandItem[]>(() => {
    const now = Date.now();
    const text = q.trim();
    const out: CommandItem[] = [];
    // Something picked before isn't a guess, however loosely it matches.
    const push = (it: CommandItem) => out.push({ ...it, score: it.score + boost(usage, it.id, now), match: usage?.[it.id] ? undefined : it.match });

    // Emoji: ":fire"
    if (text.startsWith(":")) {
      const tone = Number(s["emoji.tone"]) || 0;
      // Best match first: ":fire" is 🔥, not "heart on fire".
      for (const found of emoji ? searchEmoji(emoji, text.slice(1)) : []) {
        if (out.length >= 30) break;
        // Checked last: it draws the emoji, slow the first time on Windows.
        const e = drawable(found, tone);
        if (!e) continue;
        push({ id: `emoji:${e.unicode}`, title: `${e.unicode}  ${e.label}`, kind: "Emoji", icon: Smile, score: 700 - out.length, run: () => copy(e.unicode, e.label) });
      }
      return out.sort((a, b) => b.score - a.score);
    }

    if (asked && "value" in asked) {
      const sum = asked.value;
      const shown = `${formatCalc(sum)}${asked.degrees ? "°" : ""}`;
      push({ id: "calc", title: `= ${shown}`, sub: `${text}${asked.radians ? " · in radians" : ""}`, kind: "Copy answer", icon: Calculator, score: 3000, run: () => copy(String(Number(sum.toPrecision(12))), `${text} = ${shown}`) });
    }
    const home = s["convert.currency"] || homeCurrency();
    convert(text, rates, home).forEach((c, i) => {
      const old = rates && parseConvert(text, rates)?.kind === "money" && Date.now() / 1000 - rates.fetched_at > 2 * 86_400;
      push({
        id: `convert:${i}`,
        title: c.title,
        sub: `${equals(c.sub)}${old ? ` · rates from ${rates!.date}` : ""}`,
        kind: "Copy answer",
        icon: ArrowRightLeft,
        score: 2950 - i,
        run: () => copy(c.copy, `${c.sub} ${c.title}`),
      });
    });
    if (ratesErr && !asked && parseConvert(text)?.kind === "money") {
      push({ id: "convert:offline", title: "Exchange rates need the internet once", sub: "Aru keeps them after that", kind: "Rates", icon: ArrowRightLeft, score: 2940, run: () => setRatesErr(false) });
    }
    const zone = zoneAnswer(text, now);
    if (zone) {
      push({ id: "zone", title: zone.title, sub: equals(zone.sub), kind: "Copy time", icon: Clock, score: 2950, run: () => copy(zone.copy, `${zone.sub} ${zone.title}`) });
    }
    // No translator inside Aru (no AI, no keys): this opens Google Translate
    // in the browser with the text filled in.
    const tr = parseTranslate(text);
    if (tr) {
      const short = tr.text.length > 40 ? `${tr.text.slice(0, 39)}…` : tr.text;
      push({
        id: "translate",
        title: `Translate “${short}” to ${tr.to.name}`,
        sub: `${tr.from ? `From ${tr.from.name} · ` : ""}Opens Google Translate in your browser`,
        kind: "Web",
        icon: Languages,
        score: 2950,
        run: () => void openUrl(tr.url).then(() => done(), fail),
      });
    }
    const timer = parseTimer(text, now);
    if (timer) {
      const mins = timer.secs >= 60 ? `${Math.round((timer.secs / 60) * 10) / 10} min` : `${timer.secs} s`;
      push({
        id: "timer",
        title: `Start a ${mins} timer`,
        sub: timer.at != null
          ? `${timer.label ? `${timer.label} · ` : ""}Ends at ${time(timer.at)}, ${relative(timer.at, now)}`
          : timer.label || undefined,
        kind: "Timer",
        icon: TimerIcon,
        score: 2900,
        run: () =>
          api
            .timerStart(timer.label || "Timer", "timer", timer.secs)
            .then(() => done("Timer started", `${mins}${timer.label ? ` · ${timer.label}` : ""}`))
            .catch((e) => fail(e)),
      });
    }
    // A reminder with no time yet: fill one in, ready to change.
    if (!timer && /^remind me (?:to )?\S/i.test(text) && !/\b(?:at|on|in|by|tomorrow|tonight)\b/i.test(text)) {
      push({ id: "remind", title: "Remind me in 10 min", sub: "Fills in the time, so you can change it", kind: "Timer", icon: TimerIcon, score: 2900, run: () => setQ(`${text} in 10 min`) });
    }
    // "open mail" and "mail panel" are after the same thing as "mail".
    const name = askedFor(text);
    if (isUrl(name) || looksLikeDomain(name)) {
      const url = /^https?:\/\//i.test(name) ? name : `https://${name}`;
      push({ id: "url", title: `Open ${name}`, kind: "Link", icon: Globe, score: 2800, run: () => void openUrl(url).then(() => done(), fail) });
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
            .catch((e) => fail(e)),
      });
    }

    const cloud = /^cloud\s+(\S[\s\S]*)/i.exec(text);
    if (cloud && features.panelOn("cloud")) {
      // Fills it in rather than sending: the project and model are picked there.
      push({
        id: "cloud",
        title: `Cloud task: ${titleOf(cloud[1])}`,
        sub: "For Claude's cloud, or T3 Code if you use it",
        kind: "Panel",
        icon: Cloud,
        score: 2700,
        run: () => {
          cloudDraft.set(cloud[1]);
          props.onPanel("cloud");
        },
      });
    }

    // The whole text counts too, for things really called "Show desktop".
    const find = (score: (query: string) => number | null) => {
      if (!text) return null;
      const whole = score(text);
      const asked = name === text ? null : score(name);
      return whole == null || (asked != null && asked > whole) ? asked : whole;
    };
    for (const a of apps) {
      const s = find((t) => fuzzyAny(t, [a.name, ...(a.also ?? [])]));
      if (s != null) push({ id: `app:${a.id}`, title: a.name, kind: "App", icon: { img: icons.get(a.id) ?? null }, score: s + 60, match: s, run: () => launch(a) });
    }
    for (const c of chromeItems()) {
      const s = find((t) => fuzzyWords(t, c.words));
      if (s != null) push({ id: c.id, title: c.title, sub: c.sub, kind: "Chrome", icon: c.icon, score: s + 55, match: s, run: c.run });
    }
    // Tools from the Tools panel (the command bar itself is one; skip it here).
    const tools = TOOLS.filter((t) => t.status === "ready" && runsHere(t) && t.id !== "command-bar" && t.id !== "app-launcher" && features.toolOn(t.id) && (!t.panel || features.panelOn(t.panel)));
    for (const t of tools) {
      // Its panel is listed below, under the same name.
      if (t.panel && PANELS.some((p) => p.id === t.panel && p.title === t.name)) continue;
      const s = find((x) => toolScore(x, t));
      if (s != null) push({ id: `tool:${t.id}`, title: t.name, sub: t.blurb, kind: "Tool", icon: t.icon, score: s + 45, match: s, run: () => runTool(t.id) });
    }
    for (const p of PANELS) {
      if (!features.panelOn(p.id)) continue;
      const s = find((t) => fuzzyWords(t, [p.title, ...(PANEL_WORDS[p.id] ?? [])]));
      // Typing a panel's exact name opens Aru's panel, not an app of the
      // same name (Mail, Calendar, Notes, Weather and Home ship with macOS).
      const exact = name.toLowerCase() === p.title.toLowerCase();
      if (s != null) push({ id: `panel:${p.id}`, title: p.title, kind: "Panel", icon: p.icon, score: s + (exact ? 80 : 40), match: s, run: () => props.onPanel(p.id) });
    }
    for (const a of actions()) {
      const s = find((t) => fuzzyWords(t, [a.title, ...a.words]));
      // With no account yet, "gmail" means setting it up, not an empty inbox.
      const lift = a.id === "act:setup" && !accounts.length ? 30 : 0;
      if (s != null) push({ id: a.id, title: a.title, kind: "Command", icon: a.icon, score: s + 40 + lift, match: s, run: a.run });
    }
    if (text.length >= 2) {
      for (const sn of snippets) {
        const s = fuzzyAny(text, [sn.trigger, sn.text]);
        if (s != null) push({ id: `snip:${sn.trigger}`, title: sn.trigger, sub: sn.text.slice(0, 80), kind: "Snippet", icon: TextCursorInput, score: s + 20, match: s, run: () => copy(sn.text, sn.trigger) });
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
      push({ id: "web", title: `Search ${e.label} for “${query}”`, kind: "Web", icon: Search, score: -1000, run: () => void openUrl(e.url + encodeURIComponent(query)).then(() => done(), fail) });
    }

    // Calls you can join: on now, or starting within 15 minutes. The same
    // selector as Home, so both offer the same calls. Two at once are each
    // listed with their time and account rather than picking one.
    joinableCalls(events, now).slice(0, 3).forEach((call, n) => {
      const when = call.start <= now ? "on now" : relative(call.start, now);
      const join = {
        // Which occurrence, never a position: two calls must not share an id.
        id: `join:${call.key}`,
        title: `Join ${call.title}`,
        sub: `${when} · ${time(call.start)} · ${call.source}`,
        kind: "Meeting",
        icon: Video,
        run: () => void joinCall(call),
      };
      if (!text) push({ ...join, score: 4000 - n });
      else {
        const sc = fuzzyAny(text, ["join", "join meeting", "meeting", "call", call.title]);
        if (sc != null) push({ ...join, score: sc + 500 - n });
      }
    });

    if (!text) {
      // An agent waiting on you comes first.
      for (const a of agents.filter((x) => x.state === "waiting")) {
        push({ id: `agent:${a.tool}:${a.id}`, title: `${agentLabel(a)} needs you`, sub: a.ask?.detail || a.note || undefined, kind: "Agent", icon: Hand, score: 5000, run: () => props.onPanel("agents") });
      }
      // Nothing typed: the apps and commands used most, then starters.
      const recent = Object.entries(usage)
        .sort((a, b) => boost(usage, b[0], now) - boost(usage, a[0], now))
        .map(([id]) => id);
      for (const id of new Set([...recent, ...STARTERS])) {
        if (out.length >= EMPTY_ROWS) break;
        const app = id.startsWith("app:") ? apps.find((a) => `app:${a.id}` === id) : null;
        if (app) push({ id, title: app.name, kind: "App", icon: { img: icons.get(app.id) ?? null }, score: 100, run: () => launch(app) });
        const act = actions().find((a) => a.id === id);
        if (act) push({ id, title: act.title, kind: "Command", icon: act.icon, score: 100, run: act.run });
        const ch = id.startsWith("chrome:") ? chromeItems().find((c) => c.id === id) : null;
        if (ch) push({ id, title: ch.title, sub: ch.sub, kind: "Chrome", icon: ch.icon, score: 100, run: ch.run });
        const tool = id.startsWith("tool:") ? tools.find((t) => `tool:${t.id}` === id) : null;
        if (tool) push({ id, title: tool.name, sub: tool.blurb, kind: "Tool", icon: tool.icon, score: 100, run: () => runTool(tool.id) });
        const p = id.startsWith("panel:") ? PANELS.find((x) => `panel:${x.id}` === id && features.panelOn(x.id)) : null;
        if (p) push({ id, title: p.title, kind: "Panel", icon: p.icon, score: 100, run: () => props.onPanel(p.id) });
      }
    }
    return dropGuesses(out).sort((a, b) => b.score - a.score).slice(0, 40);
    // eslint-disable-next-line react-hooks/exhaustive-deps
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q, asked, apps, chrome, clips, notes, snippets, usage, emoji, engine, agents, events, accounts, awake, screens, rates, ratesErr, s, tick]);

  /** Open a tool: its screen in the Tools panel, its panel, or run it after the bar closes. */
  function runTool(id: string) {
    const t = TOOLS.find((x) => x.id === id);
    if (!t) return;
    if (t.Comp) {
      openTool.set(t.id);
      props.onPanel("tools");
    } else if (t.panel) props.onPanel(t.panel);
    else if (t.run) {
      done();
      const flash = (title: string, body = "") => props.flash(title, body);
      void Promise.resolve(t.run({ go: props.onPanel, pickColor: props.onPickColor, pickFont: props.onPickFont, flash, fail: (e) => flash(t.name, errText(e)) })).catch((e) => flash(t.name, errText(e)));
    }
  }

  function launch(a: LauncherApp) {
    api
      .launcherOpen(a.id)
      .then(() => done())
      .catch((e) => fail(e));
  }

  /** Chrome in each of its profiles, and Incognito. */
  function chromeItems(): { id: string; title: string; sub?: string; words: string[]; icon: CommandItem["icon"]; run: () => unknown }[] {
    if (!chrome) return [];
    const go = (target: string) => () =>
      void openInChrome(target, null)
        .then(() => done())
        .catch((e) => fail(e));
    return [
      ...chrome.map((p) => ({
        id: `chrome:${p.dir}`,
        title: `Chrome: ${p.name}`,
        sub: p.email ?? undefined,
        words: [`chrome ${p.name}`, `${p.name} chrome`, "chrome", "chrome profile", ...(p.email ? [p.email] : [])],
        icon: p.picture ? { img: p.picture } : Globe,
        run: go(p.dir),
      })),
      { id: "chrome:incognito", title: "Chrome: Incognito", words: ["incognito", "chrome incognito", "private window", "chrome"], icon: VenetianMask, run: go(INCOGNITO) },
    ];
  }

  /** Move the notch one screen along, for good (Settings can undo it). */
  function nextScreen({ screens: all, current }: ScreensInfo) {
    const to = all[(all.findIndex((x) => x.id === current) + 1) % all.length];
    return {
      id: "act:screen",
      title: `Move the notch to ${to.name}`,
      words: ["move notch", "other screen", "next screen", "second screen", "monitor", "display"],
      icon: Monitor,
      run: () => {
        void set("notch.screen.name", to.main ? "" : to.name);
        void set("notch.screen", to.main ? "" : to.id).then(() => done(), fail);
      },
    };
  }

  function actions(): { id: string; title: string; words: string[]; icon: IconType; run: () => unknown }[] {
    const go = (view: string) => () => void api.openMain(view).then(() => done(), fail);
    const quiet = (p: Promise<unknown>, title: string, body = "") => void p.then(() => done(title, body)).catch((e) => fail(e));
    return [
      {
        id: "act:grabtext",
        title: "Grab text from the screen",
        words: ["ocr", "grab text", "text grab", "copy text from screen", "screenshot text"],
        icon: ScanText,
        run: () => {
          done();
          void grabText((title, body = "") => props.flash(title, body));
        },
      },
      ...(IS_LINUX && !LINUX_CAN.above
        ? []
        : [
            {
              id: "act:pin",
              title: "Pin the window in front on top",
              words: ["pin", "always on top", "pin on top", "unpin", "float"],
              icon: Pin,
              run: () => {
                done();
                void pinFront()
                  .then((w) => props.flash(w.pinned ? "Pinned on top" : "Unpinned", w.title || w.app))
                  .catch((e) => props.flash("Couldn't pin", errText(e)));
              },
            },
          ]),
      { id: "act:lock", title: IS_MAC ? "Lock Mac" : IS_LINUX ? "Lock screen" : "Lock PC", words: ["lock", "lock screen", "lock pc", "lock mac", "lock computer"], icon: Lock, run: () => quiet(api.lockPc(), "") },
      { id: "act:awake1h", title: "Keep awake for 1 hour", words: ["caffeine", "no sleep", "awake"], icon: Zap, run: () => quiet(api.awakeSet(60), "Keeping awake", "For 1 hour") },
      { id: "act:awakeoff", title: `Let ${THIS_COMPUTER} sleep again`, words: ["awake off", "sleep", "turn off keep awake"], icon: Zap, run: () => quiet(api.awakeSet(0), "Keep awake off") },
      { id: "act:dark", title: "Dark mode", words: ["theme", "night"], icon: Moon, run: () => quiet(api.darkModeSet(true), "Dark mode on") },
      { id: "act:light", title: "Light mode", words: ["theme", "day", "turn off dark mode", "dark mode off"], icon: Sun, run: () => quiet(api.darkModeSet(false), "Light mode on") },
      { id: "act:play", title: "Play / pause music", words: ["pause", "play", "music", "spotify"], icon: Pause, run: () => quiet(api.mediaControl("toggle"), "") },
      { id: "act:next", title: "Next track", words: ["skip", "music"], icon: SkipForward, run: () => quiet(api.mediaControl("next"), "") },
      { id: "act:prev", title: "Previous track", words: ["back", "music"], icon: SkipBack, run: () => quiet(api.mediaControl("prev"), "") },
      { id: "act:mute", title: "Mute sound", words: ["volume", "silence", "turn off sound"], icon: Volume2, run: () => quiet(api.setMasterMute(true), "Sound muted") },
      { id: "act:unmute", title: "Unmute sound", words: ["volume"], icon: Volume2, run: () => quiet(api.setMasterMute(false), "Sound on") },
      { id: "act:micmute", title: "Mute microphone", words: ["mic", "mic off", "turn off mic"], icon: Mic, run: () => quiet(api.setMicMute(true), "Mic muted") },
      { id: "act:micunmute", title: "Unmute microphone", words: ["mic on"], icon: Mic, run: () => quiet(api.setMicMute(false), "Mic on") },
      { id: "act:color", title: "Pick a colour from the screen", words: ["eyedropper", "colour picker", "color picker", "hex"], icon: Pipette, run: () => props.onPickColor() },
      { id: "act:font", title: "Find the font under the pointer", words: ["what font", "font finder", "typeface", "whatfont", "identify font"], icon: Type, run: () => props.onPickFont() },
      ...(screens && screens.screens.length > 1 ? [nextScreen(screens)] : []),
      ...(screens?.can_hide
        ? [
            s[SHARE_HIDE_KEY] === "1"
              ? { id: "act:share", title: "Show Aru in screen sharing", words: ["screen share", "show aru", "recording", "present"], icon: Eye, run: () => quiet(set(SHARE_HIDE_KEY, "0"), "Shown in screen sharing") }
              : { id: "act:share", title: "Hide Aru from screen sharing", words: ["screen share", "hide aru", "recording", "present", "private"], icon: EyeOff, run: () => quiet(set(SHARE_HIDE_KEY, "1"), "Hidden from screen sharing") },
          ]
        : []),
      { id: "act:inbox", title: "Open Inbox", words: ["mail", "email", "gmail"], icon: AppWindow, run: go("inbox") },
      { id: "act:calendar", title: "Open Calendar", words: ["meetings", "events", "week", "new event", "add calendar event"], icon: AppWindow, run: go("calendar") },
      { id: "act:money", title: "Open Money", words: ["spending", "income", "subscriptions"], icon: AppWindow, run: go("money") },
      { id: "act:usage", title: "Open AI usage", words: ["claude", "codex", "tokens"], icon: AppWindow, run: go("usage") },
      { id: "act:vault", title: "Open Vault", words: ["obsidian", "notes"], icon: AppWindow, run: go("vault") },
      {
        id: "act:setup",
        title: "Sign in with Google or add another email",
        words: ["gmail", "add gmail", "add email", "add account", "email setup", "setup guide", "sign in with google", "connect email", "app password"],
        icon: Mail,
        run: go("setup"),
      },
      { id: "act:settings", title: "Open Aru settings", words: ["settings", "preferences", "options"], icon: AppWindow, run: go("settings") },
      {
        id: "act:update",
        title: "Check for Aru updates",
        words: ["update", "version"],
        icon: RefreshCw,
        run: () =>
          void api
            .updateCheck()
            .then((s) => done(s.ready || s.manual ? `Aru v${s.ready ?? s.manual?.version} is out` : "Aru is up to date", s.ready ? "Click the version on the board to update" : `v${s.current}`))
            .catch((e) => fail(e)),
      },
    ].filter((a) => !(IS_LINUX && NOT_ON_LINUX.includes(a.id)) && (awake || a.id !== "act:awakeoff"));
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
          // None yet: ask again another time, as an update may bring one.
          if (!img) return void icons.delete(id);
          icons.set(id, img);
          if (live) setIconTick((t) => t + 1);
        })
        .catch(() => void icons.delete(id));
    }
    return () => {
      live = false;
    };
  }, [items]);

  const ids = items.map((it) => it.id);
  const sel = selectedIndex(ids, pick);
  // A new or edited query starts fresh at the top result.
  const setQ = (value: string) => {
    setQuery(value);
    setPick(NO_PICK);
    setNotice("");
  };
  // Results re-ranked under a deliberate choice: follow it by id, or drop it.
  useEffect(() => {
    const next = reconcile(ids, pick);
    if (next !== pick) {
      setPick(next);
      setNotice("The result you picked went away. Choose again.");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids.join("\n")]);
  useEffect(() => {
    if (sel >= 0) list.current?.querySelector<HTMLElement>(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);
  const choose = (p: Pick) => {
    setPick(p);
    setNotice("");
  };

  const run = (it: CommandItem | undefined) => {
    if (!it) return;
    setErr(null);
    const prior = pending.current;
    pending.current = it.id;
    it.run();
    // Opening a panel or a picker never calls done(): count it as used now, and leave an
    // async command that was already in flight to be counted by its own done().
    if (it.kind === "Panel" || it.kind === "Agent" || it.id === "act:color" || it.id === "act:font") {
      remember(it.id);
      pending.current = prior;
    }
  };

  return (
    <div className="cmd">
      <header className="cmd-head">
        <Search aria-hidden />
        <input
          ref={input}
          className="cmd-input"
          value={q}
          placeholder={`Search apps and commands. Try “${TRY[tip]}”`}
          role="combobox"
          aria-label="Command bar"
          aria-controls="cmd-list"
          aria-expanded={items.length > 0}
          aria-autocomplete="list"
          aria-activedescendant={sel >= 0 && items[sel] ? optionId(items[sel].id) : undefined}
          spellCheck={false}
          autoFocus
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              choose(step(ids, pick, 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              choose(step(ids, pick, -1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              // Enter runs exactly the highlighted row, or nothing.
              if (e.nativeEvent.isComposing) return;
              if (sel < 0) setNotice("Choose a result with the arrow keys first.");
              else run(items[sel]);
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
      <p className="sr-only" role="status" aria-live="polite">
        {notice || problem}
      </p>
      {problem && (
        <p className="cmd-problem" aria-hidden>
          <Calculator />
          {problem}
        </p>
      )}
      <ul className="cmd-list" id="cmd-list" role="listbox" ref={list} aria-label="Results">
        {items.map((it, i) => {
          const Icon = "img" in it.icon ? null : it.icon;
          const img = "img" in it.icon ? (icons.get(it.id.slice(4)) ?? it.icon.img) : null;
          return (
            <li
              key={it.id}
              id={optionId(it.id)}
              data-i={i}
              role="option"
              aria-selected={i === sel}
              className={`cmd-row ${i === sel ? "on" : ""}`}
              onMouseMove={() => i !== sel && choose({ id: it.id, lost: false })}
              onClick={() => run(it)}
            >
              <span className="cmd-icon">{Icon ? <Icon aria-hidden /> : img ? <img src={img} alt="" /> : <AppWindow aria-hidden />}</span>
              <span className="cmd-title truncate">
                {it.title}
                {it.sub && <span className="cmd-sub">{it.sub}</span>}
              </span>
              <span className="cmd-kind">{it.kind}</span>
              {i === sel && <CornerDownLeft className="cmd-enter" aria-hidden />}
            </li>
          );
        })}
        {items.length === 0 && (
          <li className="cmd-empty" role="option" aria-selected={false} aria-disabled="true">
            {q ? "Nothing matches." : "Type to search apps and commands. Try 12*7, 15% of 80, tea 5m, :fire, note buy milk, yt lofi."}
          </li>
        )}
      </ul>
      <footer className="cmd-foot">
        {notice ? (
          <span className="cmd-notice" aria-hidden>
            {notice}
          </span>
        ) : (
          <>
            <span>
              <kbd>↑</kbd>
              <kbd>↓</kbd> move
            </span>
            <span>
              <kbd>Enter</kbd> {ENTER_DOES[items[sel]?.kind] ?? "open"}
            </span>
          </>
        )}
        <span className="grow" />
        {!q && (
          <button type="button" className="cmd-try" onClick={() => setQ(TRY[tip])} title="Fill it in">
            Try <b>{TRY[tip]}</b>
          </button>
        )}
        {!apps.length && !err && <span>Loading apps…</span>}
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
    .map((p) => (IS_MAC && MAC_KEYS[p]) || (p === "win" ? (IS_LINUX ? "Super" : "Win") : p.charAt(0).toUpperCase() + p.slice(1)))
    .join("+");
