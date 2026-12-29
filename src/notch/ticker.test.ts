import { describe, expect, it } from "vitest";
import type { CalEvent, Stats, Timer } from "../lib/api";
import { admitAlert, agentsText, dwell, rotation, TICKER_KEYS, tickerItems, timerText, waitsItsTurn, type TickerInput } from "./ticker";

const now = new Date(2026, 11, 3, 14, 5).getTime();
const stats: Stats = {
  cpu: 23.4,
  mem_used: 6,
  mem_total: 10,
  disk_used: 1,
  disk_total: 2,
  battery: 84,
  charging: true,
  net_down: 0,
  net_up: 0,
  saver: false,
  uptime_secs: 1,
};
const ev = (title: string, inMin: number, allDay = false): CalEvent => ({
  account: "a",
  calendar: "primary",
  color: "#fff",
  id: title,
  title,
  location: "",
  description: "",
  start: Math.round((now + inMin * 60_000) / 1000),
  end: Math.round((now + (inMin + 30) * 60_000) / 1000),
  all_day: allDay,
  link: "",
  meet: "",
});
const timer = (id: number, label: string, kind: Timer["kind"], ends_at: number | null): Timer => ({
  id,
  label,
  kind,
  duration_ms: 25 * 60_000,
  ends_at,
  paused_left: ends_at === null ? 25 * 60_000 : null,
  cycles: 0,
});
const base: TickerInput = { now, stats: null, usage: null, events: [], unread: [], weather: null, media: null, unit: "C" };

describe("ticker", () => {
  it("only shows readings that have data", () => {
    expect(tickerItems([...TICKER_KEYS], base).map((i) => i.key)).toEqual(["time"]);
  });

  it("shows the running timer that ends soonest", () => {
    const timers = [
      timer(1, "Focus", "focus", now + 32 * 60_000),
      timer(2, "Tea", "timer", now + 2 * 60_000 + 41_000),
      timer(3, "Break", "break", null),
    ];
    expect(tickerItems(["timer"], { ...base, timers }).map((i) => i.text)).toEqual(["TEA 2:41 +1"]);
  });

  it("keeps a timer short enough to sit still on the pill", () => {
    expect(timerText([timer(1, "Focus", "focus", now + 12 * 60_000 + 4000)], now)).toBe("FOCUS 12:04");
    expect(timerText([timer(1, "Deep work", "focus", now + 60_000)], now)).toBe("FOCUS 1:00");
    // A long, non-Latin name is cut by characters, and stays within 15.
    const long = timerText([timer(1, "ちゃのみじかんですよ", "timer", now + 9 * 60_000)], now)!;
    expect(long).toBe("ちゃのみじか 9:00");
    expect(Array.from(long).length).toBeLessThanOrEqual(15);
    expect(timerText([timer(1, "Laundry downstairs", "timer", now + 61 * 60_000), timer(2, "x", "timer", now + 62 * 60_000)], now)!.length).toBeLessThanOrEqual(15);
  });

  it("leaves paused and finished timers off the pill", () => {
    expect(timerText([timer(1, "Tea", "timer", null)], now)).toBeNull();
    expect(timerText([timer(1, "Tea", "timer", now - 1)], now)).toBeNull();
  });

  it("keeps the countdown and extra timer count within one rotation for a long name", () => {
    const timers = [timer(1, "Very long timer name", "timer", now + 61 * 60_000), timer(2, "Tea", "timer", now + 62 * 60_000)];
    const [item] = tickerItems(["timer"], { ...base, timers });
    expect(item.text).toBe("VERY L 1H 1M +1");
    expect(dwell(item.text, 15)).toBe(4.5);
  });

  it("skips expired timers and removes the last one as soon as it ends", () => {
    const timers = [timer(1, "Done", "timer", now - 1), timer(2, "Tea", "timer", now + 1000)];
    expect(tickerItems(["timer"], { ...base, timers })[0].text).toBe("TEA 0:01");
    expect(tickerItems(["timer"], { ...base, timers, now: now + 1000 })).toEqual([]);
  });

  it("formats each reading", () => {
    const items = tickerItems([...TICKER_KEYS], {
      ...base,
      stats,
      usage: {
        claude: { five_hour: { used_percent: 41.6, resets_at: null, window_minutes: 300 }, weekly: null, read_at: 0 },
        codex: null,
        claude_connected: true,
        claude_plan: "Pro",
      },
      events: [ev("All hands", -600, true), ev("Standup", 72), ev("Later", 300)],
      unread: [
        { account: "a", primary: 3, inbox: 9, error: null },
        { account: "b", primary: 1, inbox: 1, error: null },
        { account: "c", primary: 50, inbox: 50, error: "sign in again" },
      ],
      media: { title: "Hotel California", artist: "Eagles", album: "", app: "Spotify", playing: true, art: null, position_s: null, duration_s: null },
    });
    const t = Object.fromEntries(items.map((i) => [i.key, i.text]));
    expect(t.time).toBe("14:05");
    expect(t.cpu).toBe("CPU 23%");
    expect(t.mem).toBe("MEM 60%");
    expect(t.claude).toBe("CLAUDE 42%");
    expect(t.codex).toBeUndefined();
    expect(t.meeting).toBe("Standup IN 1H 12M");
    // Counted only where the check worked, and says how many were checked.
    expect(t.mail).toBe("4 UNREAD · 2 OF 3");
    expect(t.battery).toBe("BAT 84% ↑");
    expect(t.music).toBe("♪ Hotel California");
  });

  it("never says 0 minutes before a meeting", () => {
    const at = (secs: number) => tickerItems(["meeting"], { ...base, events: [{ ...ev("Standup", 0), start: now / 1000 + secs, end: now / 1000 + 900 }] })[0].text;
    expect(at(20)).toBe("Standup IN 1M");
    expect(at(0)).toBe("15M LEFT Standup");
  });

  it("counts down in whole minutes until the meeting ends", () => {
    const meeting = { ...ev("Review", 0), end: now / 1000 + 3601 };
    const after = (seconds: number) => tickerItems(["meeting"], { ...base, now: now + seconds * 1000, events: [meeting] });
    expect(after(0)[0].text).toBe("1H 1M LEFT Review");
    expect(after(1)[0].text).toBe("1H LEFT Review");
    expect(after(3600)[0].text).toBe("1M LEFT Review");
    expect(after(3601)).toEqual([]);
  });

  it("keeps all-day events out of the meeting countdown", () => {
    expect(tickerItems(["meeting"], { ...base, events: [ev("Holiday", 0, true)] })).toEqual([]);
  });

  it("says when a full limit frees up", () => {
    const resets = now / 1000 + 2 * 3600 + 20 * 60;
    const items = tickerItems(["claude", "codex"], {
      ...base,
      usage: {
        claude: { five_hour: { used_percent: 100, resets_at: null, window_minutes: 300 }, weekly: null, read_at: 0 },
        codex: { five_hour: { used_percent: 100, resets_at: resets, window_minutes: 300 }, weekly: null, read_at: 0 },
        claude_connected: true,
        claude_plan: "Pro",
      },
    });
    expect(items.map((i) => i.text)).toEqual(["CLAUDE 100%", "CODEX FULL 2H 20M"]);
  });

  it("respects the user's choice of readings", () => {
    expect(tickerItems(["cpu"], { ...base, stats }).map((i) => i.text)).toEqual(["CPU 23%"]);
  });

  it("says which agent needs you, else how many are working", () => {
    const a = (project: string, state: string) => ({ project, state }) as Parameters<typeof agentsText>[0][number];
    expect(agentsText([])).toBeNull();
    expect(agentsText([a("x", "done")])).toBeNull();
    expect(agentsText([a("x", "working"), a("y", "working")])).toBe("2 AGENTS WORKING");
    expect(agentsText([a("x", "working"), a("aru", "waiting")])).toBe("ARU NEEDS YOU");
    expect(agentsText([a("x", "waiting"), a("aru", "waiting")])).toBe("2 AGENTS NEED YOU");
  });

  it("gives long text time to crawl", () => {
    expect(dwell("CPU 23%", 16)).toBe(4.5);
    expect(dwell("x".repeat(26), 16)).toBeCloseTo(7.3);
  });
});

describe("a waiting agent stays reachable", () => {
  it("a song doesn't replace a question while someone waits", () => {
    const ask = { kind: "agent-ask" };
    const song = { kind: "media" };
    expect(admitAlert(ask, song, 1)).toBe(ask);
    // Nobody waiting any more: the song shows.
    expect(admitAlert(ask, song, 0)).toBe(song);
    // Other alerts still come through, and a question replaces a song.
    const meeting = { kind: "meeting" };
    expect(admitAlert(ask, meeting, 1)).toBe(meeting);
    expect(admitAlert(song, ask, 1)).toBe(ask);
    expect(admitAlert(null, song, 1)).toBe(song);
    // Another app's notification waits behind all of those but the song.
    const notif = { kind: "notif" };
    expect(admitAlert(ask, notif, 1)).toBe(ask);
    expect(admitAlert(meeting, notif, 0)).toBe(meeting);
    expect(admitAlert({ kind: "timer" }, notif, 0)).toEqual({ kind: "timer" });
    expect(admitAlert(song, notif, 0)).toBe(notif);
    // They take turns, and a song doesn't cut one short.
    expect(admitAlert(notif, { kind: "notif" }, 0)).toBe(notif);
    expect(admitAlert(notif, song, 0)).toBe(notif);
    expect(admitAlert(notif, meeting, 0)).toBe(meeting);
    // So does a headset connecting, and it is told afterwards.
    const [mouse, keyboard] = [{ kind: "device" }, { kind: "device" }];
    for (const up of [ask, meeting, mouse]) expect(admitAlert(up, keyboard, 1)).toBe(up);
    expect(admitAlert(meeting, song, 0)).toBe(meeting);
    expect(admitAlert(mouse, meeting, 0)).toBe(meeting);
    expect([mouse, song, notif].map(waitsItsTurn)).toEqual([true, false, true]);
  });

  it("the pill comes back to who needs you after every other reading", () => {
    const item = (key: string, text: string) => ({ key, text }) as ReturnType<typeof tickerItems>[number];
    const items = [item("time", "10:00"), item("agents", "ARU NEEDS YOU"), item("music", "♪ x"), item("cpu", "CPU 3%")];
    const r = rotation(items, true).map((x) => x.key);
    expect(r).toEqual(["agents", "time", "agents", "music", "agents", "cpu"]);
    expect(rotation(items, false)).toBe(items);
    expect(rotation([item("agents", "ARU NEEDS YOU")], true).map((x) => x.key)).toEqual(["agents"]);
  });

  it("an inferred reset isn't shown as a reading", () => {
    const d: TickerInput = { now: 0, stats: null, events: [], unread: [], weather: null, media: null, unit: "C",
      usage: { claude: { five_hour: { used_percent: 0, resets_at: null, window_minutes: 300, reset_passed: true }, weekly: null, read_at: 0 }, codex: null, claude_connected: true, claude_plan: null } };
    expect(tickerItems(["claude"], d)).toEqual([]);
  });
});
