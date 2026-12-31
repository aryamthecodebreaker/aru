import { emit } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Bell,
  BellRing,
  Bluetooth,
  CalendarDays,
  Droplet,
  Hand,
  IndianRupee,
  LayoutGrid,
  Music,
  Pause,
  Pin,
  PinOff,
  Pipette,
  Play,
  Newspaper,
  Search,
  Settings,
  SkipBack,
  Sparkles,
  SkipForward,
  SquareTerminal,
  Sun,
  Timer as TimerIcon,
  Type as TypeIcon,
  Volume1,
  Volume2,
  VolumeX,
  type IconType,
} from "../ui/icons";
import { useEffect, useMemo, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { api, errText, type Alert, type CommandStatus, type FontInfo, type Level, type Picked, type Timer, type UpdateStatus } from "../lib/api";
import { CHIME_FLASH_KEY, CHIME_KEY, CHIME_SECS_KEY, CHIME_VOLUME_KEY, chimeOf, onRinging, ring, ringSecondsOf, stopRing, volumeOf } from "../lib/chime";
import { useEvent, useJsonSetting, useNow, useSettings } from "../lib/hooks";
import { fontCss, fontDetail, fontStyle } from "../lib/font";
import { AppFace } from "../ui/AppIcon";
import { Meter } from "../ui/controls";
import { Led, type LedEffect } from "../ui/Led";
import { Spread } from "../ui/Spread";
import { STAR_DONE } from "../lib/star";
import { BackToSearch, CommandBar, prettyHotkey } from "./command";
import { NotchDataProvider, useNotch } from "./data";
import { draggingOut } from "./dragout";
import { useHang } from "./hang";
import { PANELS, panelById } from "./panels";
import { DOCK_KEY, STARTER, arrange, dockIds, moreIds, togglePin } from "./dock";
import { IconRow } from "./iconrow";
import { droppedFiles } from "./panels/tools";
import { toolTakesFiles } from "./tools";
import { onNotch, toolFiles } from "./tools/types";
import { pillPace, statsPace } from "./pace";
import { soundState } from "./sounds";
import { hold, next, type Waiting } from "./notifQueue";
import { RestartAsk, restartAsks, useRestart } from "./restart";
import { dotMood, justDone, type DotInput } from "./dot";
import { DOT_KEY, dotLook } from "./dotlook";
import { DotShow } from "./dotshow";
import { admitAlert, dwell, rotation, TICKER_KEYS, tickerItems, waitsItsTurn, withDot, type TickerKey } from "./ticker";
import { IS_MAC } from "../lib/platform";
import { CLICK_OPEN_KEY, OVER_FULLSCREEN_KEY, SCALE_KEY, WAVE_KEY, scaleOf, stepScale } from "./look";
import { useFeatures } from "../lib/features";

type Mode = "pill" | "peek" | "open";

// Logical sizes of each state; the hover hit-test uses these, not the
// mid-animation DOM box, so the board stays open while it grows.
const SIZE: Record<Mode, { w: number; h: number }> = {
  pill: { w: 240, h: 30 },
  peek: { w: 420, h: 76 },
  open: { w: 820, h: 448 },
};
// Beside Numa (left or right position) the board keeps the pill as a top
// strip, so Numa's own pill, which stays on top, only ever covers that strip
// and never the board's controls.
const STRIP = 36;
// The pill always hangs at the window's centre (notch.rs); beside Numa the
// open board shifts this far so it opens away from the pill's outer end.
const SHIFT = (SIZE.open.w - SIZE.pill.w) / 2;
const shiftOf = (mode: Mode, side: string) => (mode !== "open" ? 0 : side === "left" ? SHIFT : side === "right" ? -SHIFT : 0);
const sizeOf = (mode: Mode, beside: boolean) => (mode === "open" && beside ? { w: SIZE.open.w, h: SIZE.open.h + STRIP } : SIZE[mode]);
// Each face is laid out at its final size from the first frame, and the
// housing grows or shrinks around it. Letting the face follow the housing
// reflowed every panel (and resized every LED canvas) on each frame of the
// animation, and squashed the layout while it opened.
const faceVars = (mode: Mode) => ({ "--face-w": `${SIZE[mode].w}px`, "--face-h": `${SIZE[mode].h}px` }) as CSSProperties;

const ALERT_ICON: Record<string, IconType> = {
  media: Music,
  agent: SquareTerminal,
  "agent-ask": Hand,
  meeting: CalendarDays,
  money: IndianRupee,
  timer: TimerIcon,
  hydration: Droplet,
  color: Pipette,
  font: TypeIcon,
  tour: Sparkles,
  command: Search,
  news: Newspaper,
  notif: BellRing,
  device: Bluetooth,
};

/** How long the colour wave keeps moving with nobody pointing at the notch. */
const WAVE_IDLE_MS = 60_000;
/** Between two steps of the colour wave: in use, and at rest. Its colours are
 *  soft, so 20 a second looks smooth and takes less than half the graphics work of 60. */
const WAVE_FLOW_MS = 50;
const WAVE_DRIFT_MS = 500;
/** The housing's open/fold transition (320 ms in notch.css), plus a frame. */
const RESIZE_MS = 340;
/** How long a new volume or brightness stays on the pill. */
const LEVEL_MS = 1600;
/** How long a notification stays up when another one is waiting. */
const TURN_MS = 3500;
const RELEASES = "https://github.com/aryamthecodebreaker/aru/releases";

/**
 * A slow idle movement, one small step at a time. A CSS animation, even one
 * with steps(), makes the browser draw the notch 60 times a second for as long
 * as it runs; the pill is on screen all day, so that adds up.
 */
function useSteps<T extends HTMLElement>(ref: RefObject<T | null>, on: boolean, ms: number, step: (el: T, n: number) => void) {
  const fn = useRef(step);
  fn.current = step;
  useEffect(() => {
    if (!on || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let n = 0;
    const id = window.setInterval(() => ref.current && fn.current(ref.current, ++n), ms);
    return () => window.clearInterval(id);
  }, [ref, on, ms]);
}

export function NotchApp() {
  return (
    <NotchDataProvider>
      <Notch />
    </NotchDataProvider>
  );
}

function Notch() {
  const { s, set } = useSettings();
  const { setStatsPace, stats } = useNotch();
  const [hover, setHover] = useState(false);
  const [peek, setPeek] = useState<Waiting | null>(null);
  const [picking, setPicking] = useState<Picked | null | "start">(null);
  // Font finding: what's under the pointer (null = no readable text yet).
  const [fontPick, setFontPick] = useState<{ f: FontInfo | null } | null>(null);
  const [colorRecent, setColorRecent] = useJsonSetting<string[]>("color.recent", []);
  const [fontRecent, setFontRecent] = useJsonSetting<FontInfo[]>("font.recent", []);
  const [apps, setApps] = useState(false);
  // Hovering while a new track is showing opens straight to the player,
  // without changing the panel the board normally opens on.
  const [override, setOverride] = useState<string | null>(null);
  // The command bar (Alt+Space), and a panel opened from it.
  const [command, setCommand] = useState(false);
  const [cmdPanel, setCmdPanel] = useState<string | null>(null);
  const pinned = s["notch.pinned"] === "1";
  const side = s["notch.position"] || (IS_MAC ? "center" : "left");
  const beside = side !== "center";
  // A panel switched off in Settings (Features) opens Home instead.
  const features = useFeatures();
  const asked = panelById(cmdPanel ?? override ?? s["notch.panel"]);
  const panel = asked && features.panelOn(asked.id) ? asked : PANELS[0];
  useEffect(() => void api.notchPanel(panel.id).catch(() => {}), [panel.id]);

  // A question about unsaved work stays up until it's answered.
  const restart = useRestart();
  const asks = restartAsks(restart);
  const mode: Mode = picking || fontPick ? "peek" : command || hover || pinned || asks ? "open" : peek ? "peek" : "pill";
  const hang = useHang(mode);
  // A full-screen app (a game, a video, a presentation) is in front on the
  // notch's screen: the pill tucks away above the edge, like the taskbar.
  // Alerts still drop down; the shortcut still opens the command bar.
  // With "Stay on top of full screen" on, the pill stays, but holds still.
  const [fullscreen, setFullscreen] = useState(false);
  useEvent<boolean>("notch:fullscreen", setFullscreen);
  const behind = fullscreen && mode === "pill";
  const away = behind && s[OVER_FULLSCREEN_KEY] !== "1";
  // Nobody has touched the computer for a minute: hold the pill still.
  const [resting, setResting] = useState(false);
  useEvent<boolean>("notch:resting", setResting);
  // Open on click (Home or Settings): hovering the pill doesn't open the
  // board; Rust says when the pointer is on it and the pill wiggles and glows.
  const [nudge, setNudge] = useState(false);
  useEvent<boolean>("notch:nudge", setNudge);
  // Over a full-screen app it needs a click too, whatever that setting says.
  const byClick = s[CLICK_OPEN_KEY] === "1" || behind;
  const nudging = nudge && mode === "pill" && byClick;
  // Colour wave: rivers of colour flowing round the inside rim of the housing,
  // under the board. They flow smoothly while the notch is in use (open, an
  // alert, a nudge) and drift slowly, in steps, the rest of the time.
  const wave = s[WAVE_KEY] === "1";
  // In click mode the board can stay open for a long time; after a minute
  // with no pointer on the notch the wave drops to its slow drift, and
  // flows again when the pointer comes back.
  const [stillWave, setStillWave] = useState(false);
  useEffect(() => {
    if (!wave || mode === "pill") return;
    let t = window.setTimeout(() => setStillWave(true), WAVE_IDLE_MS);
    const wake = () => {
      setStillWave(false);
      window.clearTimeout(t);
      t = window.setTimeout(() => setStillWave(true), WAVE_IDLE_MS);
    };
    window.addEventListener("pointermove", wake);
    return () => {
      window.clearTimeout(t);
      window.removeEventListener("pointermove", wake);
      setStillWave(false);
    };
  }, [wave, mode]);
  const waveLive = (mode !== "pill" && !stillWave) || nudging;
  const waveRef = useRef<HTMLDivElement>(null);
  const turned = useRef([0, 0]);
  useSteps(waveRef, wave && (waveLive || (!behind && !resting && !stats?.saver)), waveLive ? WAVE_FLOW_MS : WAVE_DRIFT_MS, (el) => {
    // Degrees a second: one river each way, a turn in 16 s and 11 s in flow.
    const [a, b] = waveLive ? [22.5, 32.7] : [6, 8];
    const secs = (waveLive ? WAVE_FLOW_MS : WAVE_DRIFT_MS) / 1000;
    turned.current = [(turned.current[0] + a * secs) % 360, (turned.current[1] + b * secs) % 360];
    el.style.setProperty("--turn", `${turned.current[0].toFixed(2)}deg`);
    el.style.setProperty("--turn-back", `${-turned.current[1].toFixed(2)}deg`);
  });
  // While the housing grows or folds, its rim moves through the board; the
  // rivers fade out for the resize, and opening brightens them once the board
  // is fully there.
  const [resizing, setResizing] = useState(false);
  const [burst, setBurst] = useState(false);
  const wasOpen = useRef(mode === "open");
  useEffect(() => {
    const isOpen = mode === "open";
    if (isOpen === wasOpen.current) return;
    wasOpen.current = isOpen;
    if (!wave) return;
    setResizing(true);
    setBurst(false);
    let t2 = 0;
    const t1 = window.setTimeout(() => {
      setResizing(false);
      if (!isOpen) return;
      setBurst(true);
      t2 = window.setTimeout(() => setBurst(false), 900);
    }, RESIZE_MS);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      setResizing(false);
    };
  }, [mode, wave]);
  // Read machine stats only as often as something on show needs them.
  const [tickerKeys] = useJsonSetting<TickerKey[]>("ticker.items", [...TICKER_KEYS]);
  const hasMessage = s["message.on"] === "1" && !!s["message.text"];
  const statsMs = statsPace({ open: mode === "open", away, message: hasMessage, ticker: tickerKeys });
  useEffect(() => setStatsPace(statsMs), [statsMs]); // eslint-disable-line react-hooks/exhaustive-deps
  // Beside Numa the board grows from the pill's outer end, so the faces
  // hang from that end too (opening, and folding back into the pill), not
  // from the middle, or they'd slide across while the housing moves.
  const lastMode = useRef(mode);
  const edge = useRef(beside && mode === "open");
  if (lastMode.current !== mode) {
    edge.current = beside && (mode === "open" || lastMode.current === "open");
    lastMode.current = mode;
  }

  useEvent<boolean>("notch:command", (on) => {
    setCommand(on);
    setCmdPanel(null);
    setApps(false);
  });
  const closeCommand = (refocus: boolean) => void api.commandClose(refocus).catch(() => {});
  // While the command bar is open: Esc in a panel goes back to the search,
  // a click outside the board or switching to another app closes it.
  const cmdPanelRef = useRef(cmdPanel);
  cmdPanelRef.current = cmdPanel;
  useEffect(() => {
    if (!command) return;
    const onKey = (e: KeyboardEvent) => {
      if (!e.defaultPrevented && !e.isComposing && e.key === "Escape" && cmdPanelRef.current) {
        e.preventDefault();
        setCmdPanel(null);
      }
    };
    const onDown = (e: MouseEvent) => {
      if (!(e.target as Element).closest?.(".shell")) closeCommand(true);
    };
    const onBlur = () => closeCommand(false);
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("blur", onBlur);
    };
  }, [command]);

  // Hold Ctrl (or Alt) and scroll over the notch to resize it (80% to 130%).
  const scaleRef = useRef(100);
  scaleRef.current = scaleOf(s[SCALE_KEY]);
  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.altKey) return;
      e.preventDefault();
      const next = stepScale(scaleRef.current, e.deltaY < 0 ? 1 : -1);
      if (next !== scaleRef.current) void set(SCALE_KEY, String(next / 100));
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, [set]);

  // Counts what Rust said about the pointer (see the hit area, below).
  const [hovers, setHovers] = useState(0);
  useEvent<boolean>("notch:hover", (h) => {
    // Tell Rust the page is alive; one that never answers gets reloaded.
    void api.notchHoverAck().catch(() => {});
    setHover(h);
    setHovers((n) => n + 1);
    // Looking at the notch answers a ringing timer.
    if (h) stopRing();
    // The first-run tour in the main window waits for this.
    if (h) void emit("tour:notch-opened").catch(() => {});
    if (h && peek?.kind === "media") setOverride("media");
    // An agent asking for you opens straight to the agents board.
    if (h && peek?.kind === "agent-ask") setOverride("agents");
    // A request nobody has looked at yet: even after its peek is gone (a
    // song came in, or the peek timed out) the next hover goes to it.
    else if (h && askUnseen.current && !peek) setOverride("agents");
    if (h && (peek?.kind === "agent-ask" || !peek)) askUnseen.current = false;
    // A meeting alert opens to the calendar, where Join is one click.
    if (h && peek?.kind === "meeting") setOverride("calendar");
    // A news pop-up opens to the story list.
    if (h && peek?.kind === "news") setOverride("news");
    if (h && peek?.kind === "notif") setOverride("notifs");
    if (!h) {
      setApps(false);
      setOverride(null);
    }
  });

  // Alerts: show for a few seconds, newest wins. Other apps' notifications
  // and device batteries take turns instead, and wait for what outranks them.
  const peekTimer = useRef<number>(0);
  // A peek's timer must not fire after the notch goes away.
  useEffect(() => () => window.clearTimeout(peekTimer.current), []);
  const fullscreenRef = useRef(fullscreen);
  fullscreenRef.current = fullscreen;
  const { agents } = useNotch();
  const waitingCount = agents.filter((x) => x.state === "waiting").length;
  const anyWaiting = waitingCount > 0;
  const peekRef = useRef(peek);
  peekRef.current = peek;
  const waitingRef = useRef(waitingCount);
  waitingRef.current = waitingCount;
  // True from a new "needs you" until the board has been opened on it.
  const askUnseen = useRef(false);
  // Alerts waiting for the one that's up to go.
  const waiting = useRef<Waiting[]>([]);
  const peekSince = useRef(0);
  const canPeek = useRef(true);
  canPeek.current = mode === "pill" || (mode === "peek" && !picking && !fontPick);
  const showPeek = (a: Waiting, ms: number) => {
    setPeek(a);
    peekRef.current = a; // the next alert can come before the page is drawn
    peekSince.current = Date.now();
    endPeekIn(ms);
  };
  const endPeekIn = (ms: number) => {
    window.clearTimeout(peekTimer.current);
    peekTimer.current = window.setTimeout(() => showNext() || setPeek(null), ms);
  };
  /** The next alert in line, if the notch is free for it. Another app's
   *  message has no business on top of a film or a presentation. */
  const showNext = () => {
    if (!canPeek.current) return false;
    const [a, rest] = next(waiting.current, fullscreenRef.current);
    waiting.current = rest;
    if (a) showPeek(a, rest.length ? TURN_MS : 6000);
    return !!a;
  };
  const readingNotifs = mode === "open" && panel.id === "notifs";
  useEffect(() => {
    // The list has them all.
    if (readingNotifs) waiting.current = waiting.current.filter((a) => a.kind !== "notif");
    else if (!peek) showNext();
  }, [readingNotifs, peek, mode, fullscreen]); // eslint-disable-line react-hooks/exhaustive-deps
  useEvent<Alert>("notch:alert", (a) => {
    // A new track isn't worth dropping over a film or a game.
    if (fullscreenRef.current && a.kind === "media") return;
    if (a.kind === "notif" && readingNotifs) return;
    if (a.kind === "agent-ask") askUnseen.current = true;
    const cur: Waiting | null = peekRef.current;
    if (a.about) {
      // The headphones that just connected have said today's battery level.
      if (cur?.about === a.about) return showPeek(a, 6000);
      const i = waiting.current.findIndex((x) => x.about === a.about);
      if (i >= 0) {
        waiting.current = waiting.current.map((x, j) => (j === i ? a : x));
        return;
      }
    }
    const mayShow = admitAlert(cur, a, waitingRef.current) === a;
    if (a.kind === "notif" || (!mayShow && waitsItsTurn(a))) {
      waiting.current = hold(waiting.current, a);
      if (mayShow) showNext();
      // Someone's next: a notification on show gets its turn, not longer.
      else if (cur?.kind === "notif") endPeekIn(Math.max(0, TURN_MS - (Date.now() - peekSince.current)));
      return;
    }
    // A song doesn't push a waiting question off the notch.
    if (!mayShow) return;
    // Cut off before it could be read: it comes back afterwards.
    if (cur && (cur.kind === "device" || (cur.kind === "notif" && cur.from)) && Date.now() - peekSince.current < TURN_MS) waiting.current = [cur, ...waiting.current];
    // A question from an agent stays up longer: it's waiting on you.
    showPeek(a, a.kind === "media" ? 4500 : a.kind === "agent-ask" ? 20_000 : 6000);
  });
  // A timer ran out: ring (unless the sound is off) and flash the notch until
  // you look at it, or for the time set (3 s by default). The "Timer done" peek stays up for as
  // long as it rings.
  const [ringing, setRinging] = useState(false);
  useEffect(() => onRinging(setRinging), []);
  const settingsRef = useRef(s);
  settingsRef.current = s;
  useEvent<Timer>("timer:done", () => {
    const cur = settingsRef.current;
    const secs = ringSecondsOf(cur[CHIME_SECS_KEY]);
    ring(chimeOf(cur[CHIME_KEY]), volumeOf(cur[CHIME_VOLUME_KEY]), secs);
    if (peekRef.current?.kind === "timer") {
      window.clearTimeout(peekTimer.current);
      peekTimer.current = window.setTimeout(() => setPeek(null), Math.max(6000, secs * 1000));
    }
  });
  // The volume or the screen's brightness changed: the pill shows the new
  // level in place of its readings. It doesn't grow, so a held key is calm.
  const [level, setLevel] = useState<Level | null>(null);
  const levelTimer = useRef<number>(0);
  useEffect(() => () => window.clearTimeout(levelTimer.current), []);
  useEvent<Level>("notch:level", (l) => {
    setLevel(l);
    window.clearTimeout(levelTimer.current);
    levelTimer.current = window.setTimeout(() => setLevel(null), LEVEL_MS);
  });
  const flashing = ringing && s[CHIME_FLASH_KEY] !== "0";

  // Once nothing is waiting any more, drop a stale "needs you" peek.
  useEffect(() => {
    if (!anyWaiting) askUnseen.current = false;
    if (!anyWaiting && peek?.kind === "agent-ask") setPeek(null);
  }, [anyWaiting, peek?.kind]);

  // Colour picking: the pill shows the colour under the cursor.
  useEvent<Picked>("color:hover", (p) => setPicking(p));
  useEvent<Picked>("color:picked", (p) => {
    setPicking(null);
    void api.clipCopy(p.hex);
    void setColorRecent([p.hex, ...colorRecent.filter((h) => h !== p.hex)].slice(0, 16));
    showLocal({ kind: "color", title: p.hex, body: "Copied to clipboard", art: null });
  });
  useEvent("color:cancelled", () => setPicking(null));
  // Font finding: the pill names the font under the cursor.
  useEvent<FontInfo | null>("font:hover", (f) => setFontPick({ f }));
  useEvent<FontInfo>("font:picked", (f) => {
    setFontPick(null);
    void api.clipCopy(f.family);
    void setFontRecent([f, ...fontRecent.filter((r) => fontCss(r) !== fontCss(f))].slice(0, 10));
    showLocal({ kind: "font", title: f.family, body: `Copied · ${fontDetail(f)}`, art: null });
  });
  useEvent("font:notfound", () => {
    setFontPick(null);
    showLocal({ kind: "font", title: "No font there", body: "That app doesn't share its text. Try a browser, Word or Notepad.", art: null });
  });
  useEvent("font:cancelled", () => setFontPick(null));
  const pickColor = () => {
    setPicking("start");
    api.colorPick().catch((e) => {
      setPicking(null);
      showLocal({ kind: "color", title: "Can't pick a colour", body: errText(e), art: null });
    });
  };
  const pickFont = () => {
    setFontPick({ f: null });
    api.fontPick().catch((e) => {
      setFontPick(null);
      showLocal({ kind: "font", title: "Can't read fonts", body: errText(e), art: null });
    });
  };
  const showLocal = (a: Alert) => {
    setPeek(a);
    window.clearTimeout(peekTimer.current);
    peekTimer.current = window.setTimeout(() => setPeek(null), 4000);
  };
  const say = (title: string, body = "") => showLocal({ kind: "command", title, body, art: null });
  useEffect(() => {
    onNotch.say = say;
    return () => void (onNotch.say = null);
  });

  // Files dropped on the notch go to the converter when it's open, else the shelf.
  const panelRef = useRef(panel.id);
  panelRef.current = panel.id;
  useEffect(() => {
    let un: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        // Files carried onto the pill open the board, on the Shelf unless the
        // image converter or a file tool is up, so you can see where they'll land.
        const toTool = panelRef.current === "tools" && toolTakesFiles();
        if (e.payload.type === "enter") {
          if (panelRef.current !== "converter" && !toTool) setOverride("shelf");
          void api.notchOpen().catch(() => {});
          return;
        }
        if (e.payload.type !== "drop" || e.payload.paths.length === 0) return;
        // From the Shelf, dropped back where it was.
        if (draggingOut()) return;
        const paths = [...new Set(e.payload.paths)];
        if (panelRef.current === "converter") droppedFiles.set((f) => [...f, ...paths.filter((p) => !f.includes(p))]);
        else if (toTool) toolFiles.set(paths);
        else {
          void addToShelf(paths);
          void set("notch.panel", "shelf");
        }
      })
      .then((u) => {
        // The notch closed before the listener arrived: remove it now.
        if (disposed) u();
        else un = u;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      un?.();
    };
  }, [set]);
  const [shelf, setShelf] = useJsonSetting<{ kind: "file" | "text"; value: string; at: number }[]>("shelf.items", []);
  const shelfRef = useRef(shelf);
  shelfRef.current = shelf;
  const addToShelf = (paths: string[]) =>
    setShelf([...paths.filter((p) => !shelfRef.current.some((i) => i.value === p)).map((p) => ({ kind: "file" as const, value: p, at: Date.now() })), ...shelfRef.current]);

  // Report the visible area so Rust knows where hovering counts. Again after
  // every hover: Rust goes back to the pill's area when the pointer leaves,
  // and a pinned board stays open, so clicks would fall through most of it.
  useLayoutEffect(() => {
    // Tucked away: nothing to hover.
    if (away) return void api.notchSetHit({ x: 0, y: 0, w: 0, h: 0 });
    const { w, h } = sizeOf(mode, beside);
    const x = (window.innerWidth - w) / 2 + shiftOf(mode, side);
    // The pill gets a few extra pixels below so it's easy to hit.
    void api.notchSetHit({ x, y: 0, w, h: mode === "pill" ? h + 6 : h });
    // Again after each fold: Rust puts the area back to the pill's then, which
    // is too small when a peek or a colour being picked is up.
  }, [mode, beside, side, away, hovers]);

  return (
    <div
      ref={hang.ref}
      className={`hang ${mode} ${hang.carried ? "carried" : ""} ${hang.landed ? "landed" : ""} ${away ? "away" : ""} ${flashing ? "ringing" : ""} ${nudging ? "nudge" : ""}`}
      style={{ left: shiftOf(mode, side) }}
      aria-hidden={away || undefined}
      {...hang.handlers}
    >
      {mode === "pill" && (
        <>
          <i className="wire l" aria-hidden />
          <i className="wire r" aria-hidden />
        </>
      )}
      <div
        className={`shell ${mode} ${beside ? `beside beside-${side}` : ""} ${beside && edge.current ? "edge" : ""}`}
        style={{ width: sizeOf(mode, beside).w, height: sizeOf(mode, beside).h, ...faceVars(mode) }}
        onClickCapture={ringing ? () => stopRing() : undefined}
        title={mode === "pill" ? `${byClick ? "Click to open · " : ""}Drag along the top edge to move · ${IS_MAC ? "pinch" : "Ctrl+scroll"} to resize` : undefined}
      >
        {/* First child, so the board's faces all paint over it. */}
        {wave && <div ref={waveRef} className={`wave ${waveLive ? "live" : ""} ${burst ? "burst" : ""} ${resizing ? "resizing" : ""}`} aria-hidden />}
        {mode === "open" && beside && (
          <div className="board-strip">
            <Pill level={level} />
          </div>
        )}
        {mode === "pill" && <Pill frozen={behind || resting} away={away} resting={resting} level={level} />}
        {mode === "peek" && (picking ? <PickPeek p={picking === "start" ? null : picking} /> : fontPick ? <FontPeek f={fontPick.f} /> : peek && <PeekFace a={peek} onOpen={() => void api.notchOpen().catch(() => {})} />)}
        {mode === "open" && command && !cmdPanel && (
          <CommandBar
            onClose={closeCommand}
            onPanel={(id) => {
              setApps(false);
              setCmdPanel(id);
            }}
            onPickColor={() => {
              closeCommand(false);
              pickColor();
            }}
            onPickFont={() => {
              closeCommand(false);
              pickFont();
            }}
            flash={say}
          />
        )}
        {mode === "open" && !(command && !cmdPanel) && (
          <Board
            panel={panel.id}
            apps={apps}
            pinned={pinned}
            onBack={command ? () => setCmdPanel(null) : undefined}
            onApps={() => setApps((a) => !a)}
            onPanel={(id) => {
              setApps(false);
              setOverride(null);
              if (command) setCmdPanel(id);
              else void set("notch.panel", id);
            }}
            onPin={() => void set("notch.pinned", pinned ? "0" : "1")}
            onPickColor={() => {
              pickColor();
            }}
            onPickFont={pickFont}
          />
        )}
        {mode === "open" && asks && restart && <RestartAsk key={`${restart.id}${restart.stage}`} r={restart} />}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------- pill

/** When the last agent finished that Dot celebrated. Kept here because the pill
 *  makes way for every alert, that one's included. */
let cheered = 0;

const dotNow = (d: ReturnType<typeof useNotch>, more: Pick<DotInput, "resting" | "off" | "visit">): DotInput => ({ now: Date.now(), stats: d.stats, agents: d.agents, media: d.media, timers: d.timers, events: d.events, weather: d.weather, ...more });

/** `frozen`: nobody is looking, or they're watching something full screen,
 *  so the text doesn't move. `away`: tucked out of sight altogether. */
function Pill({ frozen = false, away = false, resting = false, level }: { frozen?: boolean; away?: boolean; resting?: boolean; level: Level | null }) {
  const d = useNotch();
  const { s } = useSettings();
  const message = s["message.on"] === "1" && s["message.text"] ? s["message.text"] : null;
  const [enabled] = useJsonSetting<TickerKey[]>("ticker.items", [...TICKER_KEYS]);
  const counting = enabled.includes("timer") && d.timers.some((t) => t.ends_at != null);
  const now = useNow(pillPace({ away, message: !!message, frozen, counting }));
  const unit = s["weather.unit"] === "F" ? "F" : "C";
  const waiting = d.agents.some((a) => a.state === "waiting");
  // Someone waiting on you is never hidden by turning the agents reading off.
  const shown = waiting && !enabled.includes("agents") ? [...enabled, "agents" as const] : enabled;
  const look = useMemo(() => dotLook(s[DOT_KEY]), [s[DOT_KEY]]); // eslint-disable-line react-hooks/exhaustive-deps
  const dotOn = enabled.includes("dot");
  const items = withDot(rotation(tickerItems(shown, { now, stats: d.stats, usage: d.usage, events: d.events, unread: d.unread, mail: d.mail, weather: d.weather, media: d.media, unit, agents: d.agents, timers: d.timers }), waiting), dotOn, waiting, !look.off.includes("asking"));
  const [i, setI] = useState(0);
  const current = items.length ? items[i % items.length] : null;

  // Each reading gets one turn, timed when it comes up. Keyed by the turn
  // (not the text), so a reading that changes every second, like a timer
  // counting down, can't keep restarting the wait and stall the rotation.
  const hasItems = items.length > 0;
  // While an agent waits, Dot comes with every round.
  const every = waiting ? 1 : look.every;
  useEffect(() => {
    if (!current || message) return;
    // Between its visits, Dot's turn is passed over.
    const after = items[(i + 1) % items.length].key === "dot" && Math.floor((i + 1) / items.length) % every ? 2 : 1;
    const id = window.setTimeout(() => setI((n) => n + after), dwell(current.text, 15) * 1000);
    return () => window.clearTimeout(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [i, current?.key, hasItems, !message]);

  // An agent just finished: Dot comes right away, once, whatever its turn.
  const done = message || !dotOn ? null : justDone(d.agents, now);
  useEffect(() => {
    if (done == null || done <= cheered || !items.some((x) => x.key === "dot") || dotMood(dotNow(d, { resting, off: look.off, visit: 0 })) !== "proud") return;
    cheered = done;
    setI((n) => {
      let to = n + 1;
      while (items[to % items.length].key !== "dot") to++;
      return to;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [done, waiting, resting]);

  const playing = d.media?.playing;
  // An agent is waiting on you: the lamp breathes until you look.
  const lamp = useRef<HTMLSpanElement>(null);
  // With nobody at the computer, or tucked away behind a full-screen app, it
  // stays lit, and breathes again when it can be seen.
  const breathing = waiting && !resting && !away;
  useSteps(lamp, breathing, 160, (el, n) => {
    el.style.opacity = String(0.65 + 0.35 * Math.cos((n % 10) * (Math.PI / 5)));
  });
  useEffect(() => {
    if (!breathing && lamp.current) lamp.current.style.opacity = "";
  }, [breathing]);
  if (level) return <LevelFace l={level} />;
  return (
    <div className="pill-face">
      <span ref={lamp} className={`pill-lamp ${waiting ? "asking" : playing ? "on" : ""}`} aria-hidden />
      {message ? (
        <Led
          text={message}
          dot={2.4}
          effect={(s["message.effect"] as LedEffect) || "scroll"}
          color={s["message.color"] || undefined}
          speed={Number(s["message.speed"]) || 22}
          align="center"
          className="grow"
          frozen={frozen}
          calm={d.stats?.saver}
        />
      ) : current?.key === "dot" ? (
        <DotFace key={i} visit={Math.floor(i / items.length / every)} frozen={frozen} resting={resting} />
      ) : (
        <Led key={current?.key} text={current?.text ?? "ARU"} dot={2.4} align="center" className={`grow pill-led ${frozen ? "unseen" : ""}`} frozen={frozen} />
      )}
    </div>
  );
}

/** Dot's turn on the pill. What it does is settled as it comes in. */
function DotFace({ visit, frozen, resting }: { visit: number; frozen: boolean; resting: boolean }) {
  const d = useNotch();
  const { s } = useSettings();
  const look = useMemo(() => dotLook(s[DOT_KEY]), [s[DOT_KEY]]); // eslint-disable-line react-hooks/exhaustive-deps
  const [mood] = useState(() => dotMood(dotNow(d, { resting, visit, off: look.off })));
  return <DotShow mood={mood} look={look} dot={2.4} still={frozen || !!d.stats?.saver} className={`grow pill-led ${frozen ? "unseen" : ""}`} />;
}

/** The volume or brightness you just set, for a moment. */
function LevelFace({ l }: { l: Level }) {
  const off = l.kind === "volume" && (l.muted || l.value === 0);
  const Icon = l.kind === "brightness" ? Sun : off ? VolumeX : l.value < 50 ? Volume1 : Volume2;
  return (
    <div className="pill-face level-face">
      <Icon aria-hidden />
      <div className="grow">
        <Meter value={l.muted ? 0 : l.value} segments={24} hot={101} label={l.kind === "brightness" ? "Screen brightness" : "Volume"} />
      </div>
      <span className="level-value">
        <Led text={l.muted ? "MUTE" : String(l.value)} dot={2.4} fit />
      </span>
    </div>
  );
}

// ---------------------------------------------------------------------- peek

type PeekProps = { a: Waiting; onOpen: () => void };
const PeekFace = (p: PeekProps) => (p.a.kind === "notif" ? <NotifPeek {...p} /> : <Peek {...p} />);

/** Another app's notification: its icon, who it's from and what it says, in
 *  ordinary letters, since names and messages come in every script. */
function NotifPeek({ a, onOpen }: PeekProps) {
  return (
    <div className="peek-face notif-peek" role="status" onClick={onOpen}>
      {a.from ? (
        <AppFace name={a.from} icon={a.art} />
      ) : (
        <span className="app-face letter">
          <BellRing aria-hidden />
        </span>
      )}
      <div className="grow">
        <div className="notif-peek-head">
          <b className="truncate">{a.title}</b>
          {a.from && a.from !== a.title && <span className="faint truncate">{a.from}</span>}
          {(a.count ?? 1) > 1 && <span className="notif-count">{a.count} new</span>}
        </div>
        <div className="notif-peek-body">{a.body}</div>
      </div>
    </div>
  );
}

function Peek({ a, onOpen }: PeekProps) {
  const Icon = ALERT_ICON[a.kind] ?? Bell;
  const color = a.kind === "color" ? a.title : null;
  // A click opens the board straight away (to the player for a new track,
  // the agents board for a question), without waiting for the hover.
  return (
    <div className="peek-face" role="status" onClick={onOpen}>
      {a.art ? (
        <img className="peek-art" src={a.art} alt="" />
      ) : color ? (
        <span className="peek-art swatch" style={{ background: color }} />
      ) : (
        <span className="peek-art icon">
          <Icon />
        </span>
      )}
      <div className="grow peek-text">
        <Led text={a.title} dot={3} label={a.title} />
        {a.body && <div className="peek-body truncate">{a.body}</div>}
      </div>
    </div>
  );
}

function PickPeek({ p }: { p: Picked | null }) {
  return (
    <div className="peek-face" role="status">
      <span className="peek-art swatch" style={{ background: p?.hex ?? "transparent" }} />
      <div className="grow peek-text">
        <Led text={p ? p.hex : "PICK A COLOUR"} dot={3} />
        <div className="peek-body">Click anywhere, or Enter to pick · Esc cancels</div>
      </div>
    </div>
  );
}

function FontPeek({ f }: { f: FontInfo | null }) {
  return (
    <div className="peek-face" role="status">
      <span className="peek-art font-art" style={f ? fontStyle(f) : undefined}>
        Aa
      </span>
      <div className="grow peek-text">
        <Led text={f ? f.family.toUpperCase() : "POINT AT SOME TEXT"} dot={3} label={f?.family} />
        <div className="peek-body truncate">{f ? `${fontDetail(f)} · Click to copy · Esc cancels` : "Click or Enter copies the font · Esc cancels"}</div>
      </div>
    </div>
  );
}

// --------------------------------------------------------------------- board

function Board(props: {
  panel: string;
  apps: boolean;
  pinned: boolean;
  /** Opened from the command bar: a way back to the search. */
  onBack?: () => void;
  onApps: () => void;
  onPanel: (id: string) => void;
  onPin: () => void;
  onPickColor: () => void;
  onPickFont: () => void;
}) {
  const d = useNotch();
  const now = useNow(15_000);
  const p = panelById(props.panel) ?? PANELS[0];
  const Icon = p.icon;
  const guide = p.guide?.(now);
  const Comp = p.Comp;
  const [hotkey, setHotkey] = useState<CommandStatus | null>(null);
  useEffect(() => void api.commandStatus().then(setHotkey).catch(() => {}), []);
  const searchTitle = hotkey?.active ? `Search apps and commands (${prettyHotkey(hotkey.active)})` : "Search apps and commands";
  const { s: settings, set: setSetting } = useSettings();
  const features = useFeatures();
  const panels = PANELS.filter((x) => features.panelOn(x.id));
  const ids = panels.map((x) => x.id);
  const docked = dockIds(settings[DOCK_KEY], ids);
  const rest = moreIds(settings[DOCK_KEY], ids);
  // A lamp on the row where something is happening right now.
  const sounds = soundState.use();
  const live = new Set<string>();
  if (d.agents.some((a) => a.state === "waiting")) live.add("agents");
  if (d.timers.some((t) => t.ends_at != null)) live.add("timers");
  if (sounds.on.length) live.add("sounds");
  const saveRow = (to: string[]) => void setSetting(DOCK_KEY, JSON.stringify({ v: 1, ids: to }));
  const pin = (id: string) => void setSetting(DOCK_KEY, JSON.stringify(togglePin(settings[DOCK_KEY], ids, id)));
  return (
    <div className="board">
      <header className="board-head">
        {props.onBack && <BackToSearch onBack={props.onBack} />}
        <button className={`apps-btn ${props.apps ? "on" : ""}`} onClick={props.onApps} aria-expanded={props.apps}>
          <LayoutGrid />
          Apps
        </button>
        <div className="board-title">
          <Icon aria-hidden />
          <h1>{props.apps ? "All panels" : p.title}</h1>
          {!props.apps && guide && <span className="guide">{guide}</span>}
        </div>
        {/* The player panel already has these controls, larger. */}
        {p.id !== "media" && <MiniPlayer />}
        {d.stats?.battery != null && (
          <span className="batt" title={d.stats.charging ? "Plugged in" : "On battery"}>
            {d.stats.battery}%<i style={{ width: `${d.stats.battery}%` }} className={d.stats.charging ? "chg" : ""} />
          </span>
        )}
        <Version />
        {/* Clicking Star also ends the main window's one-time ask. */}
        <Spread onStar={() => void setSetting(STAR_DONE, "1")} />
        <button className="icon-btn" onClick={() => void api.commandOpen()} aria-label="Search apps and commands" data-tip={searchTitle}>
          <Search />
        </button>
        <button className={`icon-btn ${props.pinned ? "on" : ""}`} onClick={props.onPin} aria-label={props.pinned ? "Unpin, close when the mouse leaves" : "Pin open"} data-tip={props.pinned ? "Unpin" : "Pin open"}>
          {props.pinned ? <PinOff /> : <Pin />}
        </button>
        <button className="icon-btn" onClick={() => void api.openMain("settings")} aria-label="Open settings" data-tip="Settings">
          <Settings />
        </button>
      </header>
      <main className="board-body" key={props.apps ? "apps" : p.id} aria-label={props.apps ? "All panels" : p.title}>
        {props.apps ? (
          <>
            <div className={`apps-grid ${docked.length === ids.length ? "all-docked" : ""}`}>
              {panels.map((x) => {
                const inDock = docked.includes(x.id);
                return (
                  <div key={x.id} className="app-cell">
                    <button className={`app-tile ${x.id === p.id ? "on" : ""}`} onClick={() => props.onPanel(x.id)}>
                      <x.icon />
                      <span>{x.short ?? x.title}</span>
                    </button>
                    {x.id !== "home" && (
                      <button
                        className={`icon-btn app-pin ${inDock ? "on" : ""}`}
                        aria-pressed={inDock}
                        aria-label={`Show ${x.title} in the bottom row`}
                        data-tip={inDock ? "In the bottom row" : "Add to the bottom row"}
                        onClick={() => pin(x.id)}
                      >
                        {inDock ? <Pin /> : <PinOff />}
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
            <div className="row apps-foot">
              <span className="faint grow">Pin the panels you use, or drag icons between the bottom row and More.</span>
              <button className="btn ghost sm" onClick={() => saveRow(STARTER)} disabled={docked.join() === dockIds(undefined, ids).join()}>
                Usual row
              </button>
              <button className="btn ghost sm" onClick={() => saveRow(ids)} disabled={!rest.length}>
                Show every panel
              </button>
            </div>
          </>
        ) : (
          <Comp go={props.onPanel} pickColor={props.onPickColor} pickFont={props.onPickFont} />
        )}
      </main>
      <IconRow
        row={docked}
        rest={rest}
        current={props.apps ? null : p.id}
        live={live}
        onPanel={props.onPanel}
        onArrange={(row, more) => void setSetting(DOCK_KEY, JSON.stringify(arrange(settings[DOCK_KEY], ids, row, more)))}
      />
    </div>
  );
}

/** The running version, quietly. When a newer one is downloaded it turns
 *  amber and installs on click (it also installs by itself when the PC has
 *  been idle for a while). Otherwise a click looks for a newer one. "What's
 *  new" stays out of sight until the pointer or keyboard is on the version. */
function Version() {
  const [st, setSt] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState<"Checking…" | "Updating…" | "Opening…" | null>(null);
  const [failure, setFailure] = useState<{ label: string; detail: string } | null>(null);
  const [upToDate, setUpToDate] = useState(false);
  const revision = useRef(0);
  const showStatus = (next: UpdateStatus) => {
    revision.current++;
    setSt(next);
    setFailure(null);
    setUpToDate(false);
  };
  useEvent<UpdateStatus>("update:status", showStatus);
  useEffect(() => {
    // A late startup reply must not replace a newer download event.
    const start = revision.current;
    let active = true;
    api.updateStatus().then((next) => {
      if (active && revision.current === start) showStatus(next);
    }).catch((e) => {
      if (active && revision.current === start) setFailure({ label: "Retry status", detail: errText(e) });
    });
    return () => { active = false; };
  }, []);
  useEffect(() => {
    if (!upToDate) return;
    const timer = window.setTimeout(() => setUpToDate(false), 4000);
    return () => window.clearTimeout(timer);
  }, [upToDate]);

  if (!st && !failure && !busy) return null;
  const url = st?.manual?.url;
  // The release notes worth reading: the update on offer, else this version.
  const notes = st && (st.ready ?? st.manual?.version ?? st.current);
  const label = st?.ready ? `Update to v${st.ready}`
    : st?.manual ? `v${st.manual.version} available`
    : upToDate ? "Up to date" : st ? `v${st.current}` : "Retry status";
  const hint = st?.ready ? "Restart Aru to install the downloaded update"
    : st?.manual ? "Open the release page to download this update"
    : "Check for updates";

  const act = async () => {
    if (busy) return;
    setFailure(null);
    setUpToDate(false);
    const start = revision.current;
    try {
      if (!st) {
        setBusy("Checking…");
        const next = await api.updateStatus();
        if (revision.current === start) showStatus(next);
      } else if (st.ready) {
        setBusy("Updating…");
        await api.updateInstall();
      } else if (url) {
        setBusy("Opening…");
        await openUrl(url);
      } else {
        setBusy("Checking…");
        const next = await api.updateCheck();
        if (revision.current === start) {
          showStatus(next);
          setUpToDate(!next.ready && !next.manual);
        }
      }
    } catch (e) {
      if (st?.ready) {
        // A failed installer may have consumed the download. Even if the
        // status read fails, never keep offering the old installer.
        const refresh = revision.current;
        const next = await api.updateStatus().catch(() => null);
        if (revision.current !== refresh) return;
        setSt(next);
        setFailure({ label: next?.ready ? "Retry install" : "Install failed · Retry", detail: errText(e) });
      } else if (revision.current === start) {
        setFailure({ label: !st ? "Retry status" : url ? "Retry link" : "Retry check", detail: errText(e) });
      }
    } finally {
      setBusy(null);
    }
  };

  const openNotes = () =>
    openUrl(`${RELEASES}/tag/v${notes}`).catch((e) => setFailure({ label: "Couldn’t open notes", detail: errText(e) }));

  return (
    <span className="ver-group">
      {notes && (
        <button className="ver-notes" aria-label={`What’s new in v${notes}`} onClick={() => void openNotes()}>
          What’s new
        </button>
      )}
      <button
        className={`ver${st?.ready || url || failure ? " ready" : ""}`}
        disabled={!!busy}
        title={failure ? `${failure.detail} · ${st ? hint : "Retry status"}` : st ? `Aru v${st.current}. ${hint}` : "Read update status"}
        onClick={() => void act()}
      >
        <span aria-live="polite">{busy ?? failure?.label ?? label}</span>
      </button>
    </span>
  );
}

/** Transport controls in the header whenever something is playing. */
function MiniPlayer() {
  const { media, controlMedia } = useNotch();
  if (!media?.title) return null;
  const control = (action: "prev" | "toggle" | "next") => void controlMedia(action).catch(() => {});
  return (
    <div className="mini-player">
      <span className="truncate" title={`${media.title} · ${media.artist}`}>
        {media.title}
      </span>
      <button className="icon-btn" aria-label="Previous track" onClick={() => control("prev")}>
        <SkipBack />
      </button>
      <button className="icon-btn" aria-label={media.playing ? "Pause" : "Play"} onClick={() => control("toggle")}>
        {media.playing ? <Pause /> : <Play />}
      </button>
      <button className="icon-btn" aria-label="Next track" onClick={() => control("next")}>
        <SkipForward />
      </button>
    </div>
  );
}
