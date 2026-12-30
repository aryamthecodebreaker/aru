// What the closed pill rolls through. Pure, so it can be tested.
import type { Agent, CalEvent, NowPlaying, Stats, Timer, Unread, UsageSnapshot, Weather } from "../lib/api";
import { agentLabel } from "../lib/api";
import { clock, tempC } from "../lib/format";
import { mailTicker, summarizeUnread, type MailSummary } from "../lib/mailsummary";

export const TICKER_KEYS = ["time", "timer", "agents", "cpu", "mem", "claude", "codex", "meeting", "mail", "weather", "battery", "music", "dot"] as const;
export type TickerKey = (typeof TICKER_KEYS)[number];

export const TICKER_LABELS: Record<TickerKey, string> = {
  time: "Time",
  timer: "Timer",
  agents: "Coding agents",
  cpu: "CPU load",
  mem: "Memory",
  claude: "Claude 5-hour limit",
  codex: "Codex 5-hour limit",
  meeting: "Next meeting",
  mail: "Unread mail",
  weather: "Weather",
  battery: "Battery",
  music: "Now playing",
  dot: "Dot",
};

export type TickerInput = {
  now: number; // ms
  stats: Stats | null;
  usage: UsageSnapshot | null;
  events: CalEvent[];
  unread: Unread[];
  /** The shared mail summary; derived from `unread` alone when missing. */
  mail?: MailSummary;
  weather: Weather | null;
  media: NowPlaying | null;
  unit: "C" | "F";
  /** Live coding agent sessions. */
  agents?: Agent[];
  timers?: Timer[];
};

function until(ms: number, round = Math.round): string {
  const m = Math.max(1, round(ms / 60_000));
  if (m < 60) return `${m}M`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h}H ${m % 60}M` : `${h}H`;
}

export function meetingLeft(end: number, now: number): string {
  return until(end * 1000 - now, Math.ceil);
}

/** Each enabled reading that has data, in a fixed order. */
export function tickerItems(enabled: TickerKey[], d: TickerInput): { key: TickerKey; text: string }[] {
  const out: { key: TickerKey; text: string }[] = [];
  const add = (key: TickerKey, text: string | null) => {
    if (text && enabled.includes(key)) out.push({ key, text });
  };
  const date = new Date(d.now);
  add("time", `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`);
  add("timer", timerText(d.timers ?? [], d.now));
  add("agents", agentsText(d.agents ?? []));
  if (d.stats) {
    add("cpu", `CPU ${Math.round(d.stats.cpu)}%`);
    if (d.stats.mem_total) add("mem", `MEM ${Math.round((d.stats.mem_used / d.stats.mem_total) * 100)}%`);
  }
  // A full 5-hour limit says when it frees up instead of a bare 100%.
  const limit = (name: string, l: UsageSnapshot["claude"]) => {
    const w = l?.five_hour;
    // Reset since the last reading: a 0% would be a guess, so say nothing.
    if (!w || w.reset_passed) return null;
    const left = w.resets_at != null ? w.resets_at * 1000 - d.now : 0;
    return w.used_percent >= 100 && left > 0 ? `${name} FULL ${until(left)}` : `${name} ${Math.round(w.used_percent)}%`;
  };
  add("claude", limit("CLAUDE", d.usage?.claude ?? null));
  add("codex", limit("CODEX", d.usage?.codex ?? null));
  const next = d.events
    .filter((e) => !e.all_day && e.end * 1000 > d.now && e.start * 1000 - d.now < 12 * 3_600_000)
    .sort((a, b) => a.start - b.start)[0];
  if (next) {
    const ms = next.start * 1000 - d.now;
    add("meeting", ms <= 0 ? `${meetingLeft(next.end, d.now)} LEFT ${next.title}` : `${next.title} IN ${until(ms)}`);
  }
  add("mail", mailTicker(d.mail ?? summarizeUnread(null, d.unread)));
  if (d.weather) add("weather", `${tempC(d.weather.temp_c, d.unit)} ${d.weather.label}`);
  if (d.stats?.battery != null) add("battery", `BAT ${d.stats.battery}%${d.stats.charging ? " ↑" : ""}`);
  if (d.media?.playing && d.media.title) add("music", `♪ ${d.media.title}`);
  return out;
}

/** Longest timer name on the pill, so "NAME 12:04 +1" fits without crawling. */
const TIMER_NAME_MAX = 6;

/** The running timer that ends soonest, e.g. "FOCUS 12:04" or "TEA 2:41 +1"
 *  when others are running too. Paused timers stay off the pill. */
export function timerText(timers: Timer[], now: number): string | null {
  const running = timers.filter((t) => t.ends_at != null && t.ends_at > now).sort((a, b) => a.ends_at! - b.ends_at!);
  const t = running[0];
  if (!t) return null;
  // Pomodoro phases read FOCUS / BREAK whatever they're called; a plain
  // timer shows its name, cut by characters (not bytes) to stay short.
  const raw = t.kind === "focus" ? "FOCUS" : t.kind === "break" ? "BREAK" : t.label.trim().toUpperCase() || "TIMER";
  const chars = Array.from(raw);
  const name = chars.length > TIMER_NAME_MAX ? chars.slice(0, TIMER_NAME_MAX).join("") : raw;
  const more = running.length > 1 ? ` +${running.length - 1}` : "";
  // Over an hour, minutes are enough: "LAUNDR 1H 1M", not "1:01:00".
  const left = t.ends_at! - now;
  return `${name} ${left >= 3_600_000 ? until(left) : clock(left)}${more}`;
}

/** What the pill says about coding agents: who needs you, else how many are working. */
export function agentsText(agents: Agent[]): string | null {
  const waiting = agents.filter((a) => a.state === "waiting");
  if (waiting.length === 1) return `${agentLabel(waiting[0]).toUpperCase()} NEEDS YOU`;
  if (waiting.length > 1) return `${waiting.length} AGENTS NEED YOU`;
  const working = agents.filter((a) => a.state === "working").length;
  if (working) return `${working} AGENT${working > 1 ? "S" : ""} WORKING`;
  return null;
}

/** Seconds to keep an item up: long text gets time to crawl past. */
export function dwell(text: string, fitChars: number): number {
  return text.length <= fitChars ? 4.5 : 4.5 + (text.length - fitChars) * 0.28;
}

/** The pill's rotation. While an agent waits on you, its line comes back
 *  after every other reading, so a song or the clock never hides it for long. */
export function rotation(items: { key: TickerKey; text: string }[], agentsWaiting: boolean): { key: TickerKey; text: string }[] {
  const ask = agentsWaiting ? items.find((x) => x.key === "agents") : undefined;
  if (!ask) return items;
  const rest = items.filter((x) => x !== ask);
  if (!rest.length) return [ask];
  return rest.flatMap((x) => [ask, x]);
}

/** Dot's turn comes after the readings. While an agent waits on you it stays
 *  away, or with `paws` comes right after the line that says so. It doesn't come
 *  on its own: with nothing to read, the pill says ARU. */
export function withDot(items: { key: TickerKey; text: string }[], on: boolean, agentsWaiting: boolean, paws = false): { key: TickerKey; text: string }[] {
  if (!on || !items.length) return items;
  const dot = { key: "dot" as const, text: "DOT" };
  if (!agentsWaiting) return [...items, dot];
  return paws ? [items[0], dot, ...items] : items;
}

type Peekable = { kind: string };

/** Announcements that can wait: a new track, another app's notification, a
 *  device's battery. */
const PASSING = ["media", "notif", "device"];

/** Which alert the notch should show when `incoming` arrives while `current`
 *  is up. A question from an agent (while someone is waiting), a meeting and a
 *  timer outrank a passing announcement: the track still updates the player,
 *  it just doesn't take their place. Devices and notifications don't cover
 *  each other, and a song doesn't cut one short. */
export function admitAlert<A extends Peekable>(current: A | null, incoming: A, agentsWaiting: number): A | null {
  if (!current || !PASSING.includes(incoming.kind)) return incoming;
  const stays = current.kind === "agent-ask" ? agentsWaiting > 0 : ["meeting", "timer", "device", "notif"].includes(current.kind);
  return stays ? current : incoming;
}

/** Turned away by admitAlert, is it told later? A song is already in the player. */
export const waitsItsTurn = (a: Peekable) => a.kind === "device" || a.kind === "notif";
