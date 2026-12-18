// The sound a timer makes when it ends. Synthesised with Web Audio, like the
// ambient sounds: nothing is downloaded or shipped, so it works the same on
// Windows, Mac and Linux. Tauri's webviews allow sound without a click first
// (wry turns autoplay on for WebView2, WKWebView and WebKitGTK), so a timer
// that ends while you're away from the notch still rings.

export const CHIMES = [
  { id: "bell", name: "Bell" },
  { id: "marimba", name: "Marimba" },
  { id: "beeps", name: "Beeps" },
  { id: "soft", name: "Soft" },
] as const;
export type ChimeId = (typeof CHIMES)[number]["id"];
/** What the setting can hold: a chime, or "off" for silent. */
export type ChimeSetting = ChimeId | "off";

export const CHIME_KEY = "timer.sound";
export const CHIME_VOLUME_KEY = "timer.volume";
export const CHIME_REPEAT_KEY = "timer.repeat";
export const CHIME_FLASH_KEY = "timer.flash";

/** Seconds between repeats, and the most a ring may last. */
export const RING_EVERY_S = 2.5;
export const RING_MAX_S = 30;

export function chimeOf(v: string | undefined): ChimeSetting {
  if (v === "off") return "off";
  return CHIMES.some((c) => c.id === v) ? (v as ChimeId) : "bell";
}

export function volumeOf(v: string | undefined): number {
  const n = Number(v);
  return v != null && v !== "" && Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : 0.8;
}

/**
 * How long a finished timer rings, in seconds. A countdown repeats until
 * you look (or RING_MAX_S); a Pomodoro phase change, which has already moved
 * on to the next phase, rings a few times and stops. With repeat off, one
 * phrase.
 */
export function ringSeconds(kind: string, repeat: boolean): number {
  if (!repeat) return RING_EVERY_S;
  return kind === "timer" ? RING_MAX_S : 3 * RING_EVERY_S;
}

/** Gentle start: each repeat a little louder until full volume. */
export function repeatLevel(n: number): number {
  return Math.min(1, 0.6 + n * 0.2);
}

let ctx: AudioContext | null = null;

function audio(): AudioContext | null {
  try {
    if (!ctx) ctx = new AudioContext();
    if (ctx.state === "suspended") void ctx.resume();
    return ctx;
  } catch {
    return null;
  }
}

/** One struck note: a few sine partials, each dying away on its own. */
function strike(c: AudioContext, out: AudioNode, freq: number, at: number, decay: number, partials: [number, number][], attack = 0.004) {
  const t = c.currentTime + at;
  for (const [ratio, level] of partials) {
    const o = c.createOscillator();
    o.type = "sine";
    o.frequency.value = freq * ratio;
    const g = c.createGain();
    // Higher partials fade faster, which is what makes it sound struck.
    const d = decay / Math.sqrt(ratio);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(level, t + attack);
    g.gain.exponentialRampToValueAtTime(0.0001, t + d);
    o.connect(g).connect(out);
    o.start(t);
    o.stop(t + d + 0.05);
  }
}

const BELL: [number, number][] = [[1, 1], [2, 0.32], [3, 0.12], [4.2, 0.05]];
const MARIMBA: [number, number][] = [[1, 1], [4, 0.18], [10, 0.03]];

const PHRASES: Record<ChimeId, (c: AudioContext, out: AudioNode) => void> = {
  // Two bright bell notes, falling: "ding-dong".
  bell(c, out) {
    strike(c, out, 1318.5, 0, 1.6, BELL);
    strike(c, out, 987.77, 0.32, 1.9, BELL);
  },
  // Three wooden notes going up.
  marimba(c, out) {
    [523.25, 659.25, 783.99].forEach((f, i) => strike(c, out, f, i * 0.15, 0.7, MARIMBA));
  },
  // The classic kitchen-timer beep, kept round instead of harsh.
  beeps(c, out) {
    for (let i = 0; i < 4; i++) {
      const t = c.currentTime + i * 0.16 + (i >= 2 ? 0.12 : 0);
      const o = c.createOscillator();
      o.type = "triangle";
      o.frequency.value = 1760;
      const g = c.createGain();
      g.gain.setValueAtTime(0.0001, t);
      g.gain.exponentialRampToValueAtTime(1, t + 0.01);
      g.gain.setValueAtTime(1, t + 0.08);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.11);
      o.connect(g).connect(out);
      o.start(t);
      o.stop(t + 0.15);
    }
  },
  // A warm chord that swells in and fades.
  soft(c, out) {
    [523.25, 659.25, 783.99].forEach((f, i) => strike(c, out, f, i * 0.05, 2.2, [[1, 0.7], [2, 0.12]], 0.08));
  },
};

/** Play one phrase of a chime at a volume (0-1). False if there's no audio. */
export function playChime(id: ChimeId, volume: number): boolean {
  const c = audio();
  if (!c || volume <= 0) return false;
  const out = c.createGain();
  // Headroom: several partials add up.
  out.gain.value = volume * 0.5;
  out.connect(c.destination);
  PHRASES[id](c, out);
  window.setTimeout(() => out.disconnect(), 4000);
  return true;
}

let ringTimer = 0;
let ringStop = 0;
const listeners = new Set<(on: boolean) => void>();
let ringing = false;

function setRinging(on: boolean) {
  if (on === ringing) return;
  ringing = on;
  for (const l of listeners) l(on);
}

export function isRinging() {
  return ringing;
}

export function onRinging(fn: (on: boolean) => void): () => void {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}

/**
 * Ring for `seconds`: a phrase now, then one every RING_EVERY_S, a little
 * louder each time, until stopRing() or the time is up. A silent chime still
 * "rings" so the notch can flash for the same time.
 */
export function ring(id: ChimeSetting, volume: number, seconds: number) {
  stopRing();
  setRinging(true);
  let n = 0;
  const once = () => {
    if (id !== "off") playChime(id, volume * repeatLevel(n));
    n++;
  };
  once();
  const repeats = Math.max(0, Math.round(seconds / RING_EVERY_S) - 1);
  if (repeats > 0) {
    ringTimer = window.setInterval(() => {
      once();
      if (n > repeats) window.clearInterval(ringTimer);
    }, RING_EVERY_S * 1000);
  }
  ringStop = window.setTimeout(stopRing, seconds * 1000);
}

/** Stop ringing (you looked at the notch, or it ran its course). */
export function stopRing() {
  window.clearInterval(ringTimer);
  window.clearTimeout(ringStop);
  setRinging(false);
}
