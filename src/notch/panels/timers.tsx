import { Bell, BellOff, Droplet, Pause, Play, Plus, X } from "../../ui/icons";
import { useState } from "react";
import { api, errText, type Timer } from "../../lib/api";
import { CHIME_KEY, CHIME_VOLUME_KEY, CHIMES, chimeOf, playChime, volumeOf, type ChimeSetting } from "../../lib/chime";
import { clock, stopwatch } from "../../lib/format";
import { useAsync, useNow, useSettings } from "../../lib/hooks";
import { createStore } from "../../lib/store";
import { minutesOf, POMODORO } from "../../lib/pomodoro";
import { Notice, Seg, Switch } from "../../ui/controls";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";

// The stopwatch lives in the notch window only, so it keeps running while
// you switch panels.
const watch = createStore<{ startedAt: number | null; base: number; laps: number[] }>({ startedAt: null, base: 0, laps: [] });

function left(t: Timer, now: number) {
  return t.ends_at != null ? t.ends_at - now : (t.paused_left ?? t.duration_ms);
}

/** How much of the time is still left, draining as it counts down. */
function LeftBar({ t, now }: { t: Timer; now: number }) {
  const part = t.duration_ms > 0 ? Math.min(1, Math.max(0, left(t, now) / t.duration_ms)) : 0;
  return (
    <div className={`tp-left ${t.ends_at == null ? "paused" : ""}`} aria-hidden>
      <i style={{ width: `${part * 100}%` }} />
    </div>
  );
}

export function TimersPanel() {
  const { timers } = useNotch();
  const now = useNow(250);
  const [err, setErr] = useState<string | null>(null);
  const run = (p: Promise<unknown>) => p.catch((e) => setErr(errText(e)));
  const pomo = timers.find((t) => t.kind === "focus" || t.kind === "break");
  const countdowns = timers.filter((t) => t.kind === "timer");
  const [custom, setCustom] = useState("");
  const minutes = Number(custom.trim().replace(",", "."));
  const seconds = Math.round(minutes * 60);
  const valid = /^\d*(?:[.,]\d+)?$/.test(custom.trim()) && seconds >= 1 && minutes <= 1440;

  return (
    <div className="tp">
      <section className="tp-cell">
        <h2 className="bay-h">Pomodoro</h2>
        {pomo ? (
          <>
            <Led text={clock(left(pomo, now))} dot={5} color={pomo.ends_at == null ? "var(--ink-3)" : undefined} fit />
            <LeftBar t={pomo} now={now} />
            <p className="faint">
              {pomo.kind === "focus" ? "Focus" : "Break"} · {pomo.cycles} {pomo.cycles === 1 ? "cycle" : "cycles"} done
            </p>
            <TimerButtons t={pomo} run={run} />
          </>
        ) : (
          <PomodoroStart run={run} />
        )}
      </section>

      <section className="tp-cell">
        <h2 className="bay-h">Countdown</h2>
        {countdowns.map((t) => (
          <div key={t.id} className="tp-count">
            <Led text={clock(left(t, now))} dot={4} color={t.ends_at == null ? "var(--ink-3)" : undefined} fit />
            <LeftBar t={t} now={now} />
            <span className="faint truncate">{t.ends_at == null ? `${t.label} · paused` : t.label}</span>
            <TimerButtons t={t} run={run} />
          </div>
        ))}
        <div className="row tp-presets">
          {[5, 10, 25].map((m) => (
            <button key={m} className="btn sm" onClick={() => void run(api.timerStart(`${m} min`, "timer", m * 60))}>
              {m}m
            </button>
          ))}
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              if (!valid) return;
              void run(api.timerStart(`${minutes} min`, "timer", seconds));
              setCustom("");
            }}
          >
            <input className="field tp-custom" inputMode="decimal" placeholder="Min" value={custom} onChange={(e) => setCustom(e.target.value)} aria-invalid={!!custom && !valid} title="Enter minutes, from 1 second to 24 hours" aria-label="Custom minutes" />
            <button className="icon-btn" aria-label="Start custom countdown" disabled={!valid}>
              <Plus />
            </button>
          </form>
        </div>
        <ChimeButton />
      </section>

      <Stopwatch now={now} />
      <Hydration />
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

/** Before it starts: how long to focus and to rest, then Start. Each length
 *  is saved as soon as it's a number Aru can use, and kept for next time. */
function PomodoroStart({ run }: { run: (p: Promise<unknown>) => void }) {
  const { s, set } = useSettings();
  // What's being typed, while a box has the keyboard. Left empty, the saved length stays.
  const [typing, setTyping] = useState<{ focus?: string; break?: string }>({});
  const focus = minutesOf("focus", s[POMODORO.focus.key]) ?? POMODORO.focus.usual;
  const rest = minutesOf("break", s[POMODORO.break.key]) ?? POMODORO.break.usual;
  const wrong = (k: "focus" | "break") => !!typing[k]?.trim() && minutesOf(k, typing[k]) == null;
  const field = (k: "focus" | "break", saved: number) => (
    <input
      className="field tp-min num"
      inputMode="numeric"
      maxLength={3}
      value={typing[k] ?? String(saved)}
      onChange={(e) => {
        const v = e.target.value;
        setTyping((t) => ({ ...t, [k]: v }));
        const m = minutesOf(k, v);
        if (m != null) run(set(POMODORO[k].key, String(m)));
      }}
      // Emptied to type in, with the saved length behind: selecting it instead
      // doesn't last on Linux, where the click then brings the keyboard here.
      placeholder={String(saved)}
      onFocus={() => setTyping((t) => ({ ...t, [k]: t[k] ?? "" }))}
      onBlur={() => setTyping((t) => ({ ...t, [k]: undefined }))}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
      aria-invalid={wrong(k)}
      aria-label={k === "focus" ? "Focus minutes" : "Break minutes"}
      title={`Whole minutes, 1 to ${POMODORO[k].max}`}
    />
  );
  return (
    <>
      <Led text={clock(focus * 60_000)} dot={5} color="var(--ink-3)" fit />
      <div className="tp-lengths faint">
        <span>
          {field("focus", focus)} min focus
        </span>
        <span>
          {field("break", rest)} min break
        </span>
      </div>
      <button className="btn primary sm" disabled={wrong("focus") || wrong("break")} onClick={() => run(api.timerStart("Focus", "focus", focus * 60))}>
        <Play /> Start focus
      </button>
    </>
  );
}

const CYCLE: ChimeSetting[] = [...CHIMES.map((c) => c.id), "off"];

/** The sound a finished timer makes: one click tries the next one (and
 *  plays it), round to Off. Volume and repeat are in Settings. */
function ChimeButton() {
  const { s, set } = useSettings();
  const cur = chimeOf(s[CHIME_KEY]);
  const name = cur === "off" ? "Off" : CHIMES.find((c) => c.id === cur)!.name;
  return (
    <button
      className="btn ghost sm tp-chime"
      aria-label={`Timer sound: ${name}. Click to change`}
      title="Sound when a timer ends. Click to try the next one."
      onClick={() => {
        const next = CYCLE[(CYCLE.indexOf(cur) + 1) % CYCLE.length];
        void set(CHIME_KEY, next);
        if (next !== "off") playChime(next, volumeOf(s[CHIME_VOLUME_KEY]));
      }}
    >
      {cur === "off" ? <BellOff /> : <Bell />} Sound: {name}
    </button>
  );
}

function TimerButtons({ t, run }: { t: Timer; run: (p: Promise<unknown>) => void }) {
  const paused = t.ends_at == null;
  return (
    <div className="row">
      <button className="btn sm" onClick={() => run(api.timerAction(t.id, paused ? "resume" : "pause"))}>
        {paused ? <Play /> : <Pause />} {paused ? "Resume" : "Pause"}
      </button>
      <button className="btn ghost sm" onClick={() => run(api.timerAction(t.id, "cancel"))} aria-label={`Stop ${t.label}`}>
        <X /> Stop
      </button>
    </div>
  );
}

function Stopwatch({ now }: { now: number }) {
  const w = watch.use();
  const elapsed = w.base + (w.startedAt ? Math.max(0, now - w.startedAt) : 0);
  return (
    <section className="tp-cell">
      <h2 className="bay-h">Stopwatch</h2>
      <Led text={stopwatch(elapsed)} dot={4} color={w.startedAt || elapsed ? undefined : "var(--ink-3)"} fit />
      <div className="row tp-watch">
        <button
          className={`btn sm ${w.startedAt ? "" : "primary"}`}
          onClick={() =>
            watch.set((s) => (s.startedAt ? { ...s, base: s.base + Date.now() - s.startedAt, startedAt: null } : { ...s, startedAt: Date.now() }))
          }
        >
          {w.startedAt ? <Pause /> : <Play />} {w.startedAt ? "Pause" : elapsed ? "Resume" : "Start"}
        </button>
        <button className="btn sm" disabled={!w.startedAt} onClick={() => watch.set((s) => ({ ...s, laps: [s.base + (s.startedAt ? Math.max(0, Date.now() - s.startedAt) : 0), ...s.laps] }))}>
          Lap
        </button>
        <button className="btn ghost sm" disabled={!elapsed} onClick={() => watch.set({ startedAt: null, base: 0, laps: [] })}>
          Reset
        </button>
      </div>
      {w.laps.length > 0 && (
        <ol className="tp-laps">
          {w.laps.map((l, i) => (
            <li key={i} className="num">
              <span className="faint">Lap {w.laps.length - i}</span> {stopwatch(l - (w.laps[i + 1] ?? 0))}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

function Hydration() {
  const { s, set } = useSettings();
  const water = useAsync(() => api.water(), []);
  const on = s["hydration.on"] === "1";
  const every = Number(s["hydration.minutes"]) || 45;
  const w = water.data;
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = async (delta: number) => {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      water.set(await api.waterAdd(delta));
    } catch (e) {
      setError(errText(e));
    } finally {
      setSaving(false);
    }
  };
  return (
    <section className="tp-cell">
      <h2 className="bay-h">Hydration</h2>
      {(error || (water.error && !w)) && <Notice>{error || water.error}</Notice>}
      <div className="row">
        <Led text={w ? `${w.today}/${w.goal}` : "-"} dot={4} fit />
        <span className="faint">glasses today</span>
      </div>
      <div className="tp-glasses" aria-hidden>
        {w && Array.from({ length: Math.max(w.goal, w.today) }, (_, i) => <Droplet key={i} className={i < w.today ? "amber" : "faint"} width={14} />)}
      </div>
      <div className="row">
        <button className="btn primary sm" disabled={saving || water.loading} onClick={() => void change(1)}>
          <Droplet /> I drank
        </button>
        <button className="btn ghost sm" disabled={!w?.today || saving} onClick={() => void change(-1)}>
          Undo
        </button>
      </div>
      <label className="row">
        <Switch on={on} onChange={(v) => void set("hydration.on", v ? "1" : "0")} label="Remind me to drink water" />
        <span className="muted">Remind me every</span>
      </label>
      <Seg
        label="Reminder interval"
        value={every}
        onChange={(v) => void set("hydration.minutes", String(v))}
        options={[15, 30, 45, 60].map((m) => ({ value: m, label: `${m}m` }))}
      />
    </section>
  );
}
