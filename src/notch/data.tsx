import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Account, type Agent, type CalEvent, type CalStatus, type NowPlaying, type Stats, type Timer, type Unread, type UsageSnapshot, type Weather } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { PACE_OPEN } from "./pace";

export type NotchData = {
  stats: Stats | null;
  /** Last 60 network samples, oldest first: [down, up] bytes/s. */
  net: [number, number][];
  usage: UsageSnapshot | null;
  media: NowPlaying | null;
  unread: Unread[];
  events: CalEvent[];
  /** Which calendars answered the last refresh (null until the first). */
  calStatus: CalStatus | null;
  weather: Weather | null;
  timers: Timer[];
  accounts: Account[];
  /** Live Claude Code and Codex sessions. */
  agents: Agent[];
  refreshUsage: () => void;
  refreshWeather: (force?: boolean) => void;
  /** How often to read machine stats, in ms (see pace.ts). */
  setStatsPace: (ms: number) => void;
};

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
  const [media, setMedia] = useState<NowPlaying | null>(null);
  const [unread, setUnread] = useState<Unread[]>([]);
  const [events, setEvents] = useState<CalEvent[]>([]);
  const [calStatus, setCalStatus] = useState<CalStatus | null>(null);
  const [weather, setWeather] = useState<Weather | null>(null);
  const [timers, setTimers] = useState<Timer[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [agents, setAgents] = useState<Agent[]>([]);
  const first = useRef(true);
  const [pace, setStatsPace] = useState(PACE_OPEN);

  const refreshUsage = () => void api.usage().then(setUsage).catch(() => {});
  const refreshWeather = (force = false) => void api.weather(force).then(setWeather).catch(() => {});
  const loadAccounts = () => void api.accounts().then(setAccounts).catch(() => {});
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
    api.mailUnread().then(setUnread).catch(() => {});
    api.timers().then(setTimers).catch(() => {});
    api.agents().then(setAgents).catch(() => {});
    const ids = [
      window.setInterval(refreshUsage, 60_000),
      window.setInterval(() => refreshWeather(), 30 * 60_000),
      window.setInterval(loadEvents, 5 * 60_000),
    ];
    return () => ids.forEach((i) => window.clearInterval(i));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEvent<NowPlaying | null>("media:changed", setMedia);
  useEvent<Unread[]>("mail:unread", (u) => {
    setUnread(u);
    // A sync can find a Google account signed out: pick up needs_auth.
    if (u.some((x) => x.error)) loadAccounts();
  });
  useEvent<Timer[]>("timers:changed", setTimers);
  useEvent<Agent[]>("agents:changed", setAgents);
  useEvent("calendar:changed", loadEvents);
  useEvent("accounts:changed", () => {
    loadAccounts();
    api.mailUnread().then(setUnread).catch(() => {});
  });
  useEvent<[string, string]>("settings:changed", ([k]) => {
    if (k === "weather.place") refreshWeather(true);
  });

  return (
    <Ctx.Provider value={{ stats, net, usage, media, unread, events, calStatus, weather, timers, accounts, agents, refreshUsage, refreshWeather, setStatsPace }}>
      {children}
    </Ctx.Provider>
  );
}
