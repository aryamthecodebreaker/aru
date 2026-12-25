import { emit } from "@tauri-apps/api/event";
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Account, type Agent, type CalEvent, type CalStatus, type NowPlaying, type Stats, type Timer, type Unread, type UsageSnapshot, type Weather } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { livePosition } from "../lib/lyrics";
import { keepFresh } from "../lib/retry";
import { summarizeUnread, type MailSummary } from "../lib/mailsummary";
import { useLatestMail, type LatestMail } from "./latestmail";
import { PACE_OPEN } from "./pace";

export type NotchData = {
  stats: Stats | null;
  /** Last 60 network samples, oldest first: [down, up] bytes/s. */
  net: [number, number][];
  usage: UsageSnapshot | null;
  media: NowPlaying | null;
  /** The latest unread check, one row per account ([] before the first). */
  unread: Unread[];
  /** What can honestly be said about unread mail: use this for counts. */
  mail: MailSummary;
  /** The newest unread mail itself, loaded ahead of time. */
  latestMail: LatestMail;
  events: CalEvent[];
  /** Which calendars answered the last refresh (null until the first). */
  calStatus: CalStatus | null;
  weather: Weather | null;
  timers: Timer[];
  accounts: Account[];
  /** Live coding agent sessions (Claude Code, Codex, Copilot, OpenCode and others). */
  agents: Agent[];
  refreshUsage: () => void;
  refreshWeather: (force?: boolean) => void;
  /** Play, pause or skip. The buttons answer at once; rejects if the player refused. */
  controlMedia: (action: "prev" | "toggle" | "next") => Promise<void>;
  /** How often to read machine stats, in ms (see pace.ts). */
  setStatsPace: (ms: number) => void;
};

const CHECKING: MailSummary = { state: "checking", total: 0, checked: 0, expected: 0, failing: [], lastGood: null };

const Ctx = createContext<NotchData | null>(null);

export function useNotch(): NotchData {
  const v = useContext(Ctx);
  if (!v) throw new Error("useNotch outside NotchDataProvider");
  return v;
}

/** One poller per source, shared by the ticker and every panel. */
export function NotchDataProvider({ children }: { children: ReactNode }) {
  const [stats, setStats] = useState<Stats | null>(null);
  const [net, setNet] = useState<[number, number][]>([]);
  const [usage, setUsage] = useState<UsageSnapshot | null>(null);
  const [media, setMediaRaw] = useState<NowPlaying | null>(null);
  const setMedia = (m: NowPlaying | null) => setMediaRaw(m && { ...m, at_ms: m.at_ms ?? Date.now() });
  // null until the first check answers: no answer is not "all read".
  const [unread, setUnreadRaw] = useState<Unread[] | null>(null);
  const [lastGood, setLastGood] = useState<Record<string, number>>({});
  const [accountsLoaded, setAccountsLoaded] = useState(false);
  // Requests and pushed events can arrive out of order: an older answer must
  // never replace a newer one (a stale success hiding a fresh failure).
  const mailSeq = useRef(0);
  const mailApplied = useRef(0);
  const applyUnread = (u: Unread[], n: number) => {
    if (n < mailApplied.current) return;
    mailApplied.current = n;
    setUnreadRaw(u);
    const at = Date.now();
    setLastGood((prev) => {
      const next = { ...prev };
      for (const x of u) if (!x.error) next[x.account] = at;
      return next;
    });
  };
  const loadUnread = () => {
    const n = ++mailSeq.current;
    api.mailUnread().then((u) => applyUnread(u, n)).catch(() => {});
  };
  const [events, setEvents] = useState<CalEvent[]>([]);
  const [calStatus, setCalStatus] = useState<CalStatus | null>(null);
  const [weather, setWeather] = useState<Weather | null>(null);
  const [timers, setTimers] = useState<Timer[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [agents, setAgents] = useState<Agent[]>([]);
  const first = useRef(true);
  const [pace, setStatsPace] = useState(PACE_OPEN);

  const refreshUsage = () => void api.usage().then(setUsage).catch(() => {});
  const [weatherKeeper] = useState(() => keepFresh((force) => api.weather(force).then(setWeather), 30 * 60_000));
  const refreshWeather = weatherKeeper.run;
  // Show Play/Pause flipped straight away instead of waiting for the player to
  // report it, then read back what it really did (some ignore the request).
  const settle = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(settle.current), []);
  const controlMedia = async (action: "prev" | "toggle" | "next") => {
    const readBack = () => void api.mediaNow().then(setMedia).catch(() => {});
    window.clearTimeout(settle.current);
    if (action === "toggle") {
      const at = Date.now();
      setMediaRaw((m) => m && { ...m, playing: !m.playing, position_s: livePosition(m, at), at_ms: at });
    }
    try {
      await api.mediaControl(action);
      settle.current = window.setTimeout(readBack, 1500);
    } catch (e) {
      readBack();
      throw e;
    }
  };
  const loadAccounts = () =>
    void api
      .accounts()
      .then((a) => {
        setAccounts(a);
        setAccountsLoaded(true);
      })
      .catch(() => {});
  const loadEvents = () => {
    api.calendarUpcoming().then(setEvents).catch(() => {});
    api.calendarStatus().then((s) => setCalStatus(s.refreshed_at ? s : null)).catch(() => {});
  };

  // Machine stats, at a pace set by what's on show. A change of pace
  // reads straight away, so opening the board never shows an old sample.
  useEffect(() => {
    const tickStats = () =>
      api
        .stats()
        .then((s) => {
          // The first CPU/network reading has no baseline; skip it.
          if (first.current) {
            first.current = false;
            return;
          }
          setStats(s);
          setNet((n) => [...n.slice(-59), [s.net_down, s.net_up]]);
        })
        .catch(() => {});
    tickStats();
    const id = window.setInterval(tickStats, pace);
    return () => window.clearInterval(id);
  }, [pace]);

  useEffect(() => {
    refreshUsage();
    refreshWeather();
    loadAccounts();
    loadEvents();
    api.mediaNow().then(setMedia).catch(() => {});
    loadUnread();
    api.timers().then(setTimers).catch(() => {});
    api.agents().then(setAgents).catch(() => {});
    const ids = [
      window.setInterval(refreshUsage, 60_000),
      window.setInterval(loadEvents, 5 * 60_000),
    ];
    // Back online: ask again now for what failed, here and in Rust (mail and
    // calendar). A moment later, as the network is rarely ready at once and
    // often drops again first, and not every Aru in an office together. A line
    // that comes and goes counts once per 30 seconds.
    let soon: number | undefined;
    let last = 0;
    const online = () => {
      window.clearTimeout(soon);
      soon = window.setTimeout(() => {
        last = Date.now();
        weatherKeeper.online();
        void emit("net:online").catch(() => {});
      }, Math.max(500 + Math.random() * 1000, Math.min(last + 30_000 - Date.now(), 30_000)));
    };
    window.addEventListener("online", online);
    return () => {
      ids.forEach((i) => window.clearInterval(i));
      weatherKeeper.stop();
      window.clearTimeout(soon);
      window.removeEventListener("online", online);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEvent<NowPlaying | null>("media:changed", setMedia);
  useEvent<Unread[]>("mail:unread", (u) => {
    applyUnread(u, ++mailSeq.current);
    // A sync can find a Google account signed out: pick up needs_auth.
    if (u.some((x) => x.error)) loadAccounts();
  });
  useEvent<Timer[]>("timers:changed", setTimers);
  useEvent<Agent[]>("agents:changed", setAgents);
  useEvent("calendar:changed", loadEvents);
  useEvent("accounts:changed", () => {
    loadAccounts();
    // Rows for removed accounts must not linger; the summary also joins by
    // the configured accounts, so a stale row never counts.
    loadUnread();
  });
  useEvent<[string, string]>("settings:changed", ([k]) => {
    if (k === "weather.place") refreshWeather(true);
  });

  const mail = accountsLoaded ? summarizeUnread(accounts, unread, lastGood) : CHECKING;
  const latestMail = useLatestMail(accounts, mail, unread ?? []);

  return (
    <Ctx.Provider value={{ stats, net, usage, media, unread: unread ?? [], mail, latestMail, events, calStatus, weather, timers, accounts, agents, refreshUsage, refreshWeather, controlMedia, setStatsPace }}>
      {children}
    </Ctx.Provider>
  );
}
