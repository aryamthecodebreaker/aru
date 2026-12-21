// Ambient sounds, synthesised with Web Audio (no recordings shipped).
// Each generator builds its graph into `out` and returns a stop function.
import { createStore } from "../lib/store";

export const SOUNDS = [
  { id: "rain", name: "Rain", note: "Steady rainfall" },
  { id: "forest", name: "Forest", note: "Wind and birdsong" },
  { id: "cafe", name: "Coffee shop", note: "Murmur and cups" },
  { id: "office", name: "Office", note: "Hum and keyboards" },
  { id: "lofi", name: "Lo-fi", note: "Chords and crackle" },
  { id: "fireworks", name: "Fireworks", note: "Distant booms" },
  { id: "whispers", name: "Whispers", note: "Airy murmur" },
  { id: "waves", name: "Waves", note: "Slow ocean swell" },
] as const;
export type SoundId = (typeof SOUNDS)[number]["id"];

type Gen = (ctx: AudioContext, out: AudioNode) => () => void;

let ctx: AudioContext | null = null;
let master: GainNode | null = null;
const noise: Partial<Record<"white" | "pink" | "brown", AudioBuffer>> = {};
const running = new Map<SoundId, () => void>();
let fadeTimer = 0;

export const soundState = createStore<{ on: SoundId[]; volume: number; fadeMinutes: number; fadeAt: number | null }>({ on: [], volume: 0.7, fadeMinutes: 0, fadeAt: null });

function audio() {
  if (!ctx) {
    ctx = new AudioContext();
    master = ctx.createGain();
    master.gain.value = soundState.get().volume;
    master.connect(ctx.destination);
  }
  return { ctx, master: master! };
}

function buffer(c: AudioContext, kind: "white" | "pink" | "brown"): AudioBuffer {
  const cached = noise[kind];
  if (cached) return cached;
  const len = c.sampleRate * 4;
  const b = c.createBuffer(1, len, c.sampleRate);
  const d = b.getChannelData(0);
  let b0 = 0, b1 = 0, b2 = 0, b3 = 0, b4 = 0, b5 = 0, b6 = 0, last = 0;
  for (let i = 0; i < len; i++) {
    const w = Math.random() * 2 - 1;
    if (kind === "white") d[i] = w * 0.5;
    else if (kind === "pink") {
      // Paul Kellet's filter
      b0 = 0.99886 * b0 + w * 0.0555179;
      b1 = 0.99332 * b1 + w * 0.0750759;
      b2 = 0.969 * b2 + w * 0.153852;
      b3 = 0.8665 * b3 + w * 0.3104856;
      b4 = 0.55 * b4 + w * 0.5329522;
      b5 = -0.7616 * b5 - w * 0.016898;
      d[i] = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362) * 0.11;
      b6 = w * 0.115926;
    } else {
      last = (last + 0.02 * w) / 1.02;
      d[i] = last * 3.5;
    }
  }
  noise[kind] = b;
  return b;
}

function loop(c: AudioContext, kind: "white" | "pink" | "brown") {
  const s = c.createBufferSource();
  s.buffer = buffer(c, kind);
  s.loop = true;
  s.start();
  return s;
}

function filter(c: AudioContext, type: BiquadFilterType, freq: number, q = 0.7) {
  const f = c.createBiquadFilter();
  f.type = type;
  f.frequency.value = freq;
  f.Q.value = q;
  return f;
}

function gain(c: AudioContext, v: number) {
  const g = c.createGain();
  g.gain.value = v;
  return g;
}

/** Repeat `fn` at random intervals between min and max ms. */
function every(min: number, max: number, fn: () => void): () => void {
  let id = 0;
  const tick = () => {
    fn();
    id = window.setTimeout(tick, min + Math.random() * (max - min));
  };
  id = window.setTimeout(tick, min + Math.random() * (max - min));
  return () => window.clearTimeout(id);
}

/** A short burst of filtered noise: drops, clicks, crackle. */
function burst(c: AudioContext, out: AudioNode, freq: number, dur: number, level: number, type: BiquadFilterType = "bandpass") {
  const s = c.createBufferSource();
  s.buffer = buffer(c, "white");
  const f = filter(c, type, freq, 2);
  const g = gain(c, 0);
  const t = c.currentTime;
  g.gain.setValueAtTime(level, t);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  s.connect(f).connect(g).connect(out);
  s.start(t, Math.random() * 3);
  s.stop(t + dur + 0.05);
}

function tone(c: AudioContext, out: AudioNode, type: OscillatorType, from: number, to: number, dur: number, level: number, at = 0) {
  const o = c.createOscillator();
  o.type = type;
  const g = gain(c, 0);
  const t = c.currentTime + at;
  o.frequency.setValueAtTime(from, t);
  o.frequency.exponentialRampToValueAtTime(to, t + dur);
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(level, t + Math.min(0.02, dur / 4));
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  o.connect(g).connect(out);
  o.start(t);
  o.stop(t + dur + 0.05);
}

const GENS: Record<SoundId, Gen> = {
  rain(c, out) {
    const s = loop(c, "pink");
    s.connect(filter(c, "highpass", 600)).connect(filter(c, "lowpass", 7000)).connect(gain(c, 0.55)).connect(out);
    const stop = every(15, 70, () => burst(c, out, 2500 + Math.random() * 3000, 0.05, 0.05));
    return () => (s.stop(), stop());
  },
  forest(c, out) {
    const s = loop(c, "brown");
    const wind = gain(c, 0.3);
    s.connect(filter(c, "lowpass", 700)).connect(wind).connect(out);
    const lfo = c.createOscillator();
    lfo.frequency.value = 0.07;
    const depth = gain(c, 0.15);
    lfo.connect(depth).connect(wind.gain);
    lfo.start();
    const stop = every(1800, 6000, () => {
      const base = 2600 + Math.random() * 1600;
      const n = 2 + Math.floor(Math.random() * 3);
      for (let i = 0; i < n; i++) tone(c, out, "sine", base, base * 1.35, 0.09, 0.05, i * 0.13);
    });
    return () => (s.stop(), lfo.stop(), stop());
  },
  cafe(c, out) {
    const s = loop(c, "brown");
    const murmur = gain(c, 0.45);
    s.connect(filter(c, "bandpass", 450, 0.6)).connect(murmur).connect(out);
    const p = loop(c, "pink");
    p.connect(filter(c, "bandpass", 1200, 1.2)).connect(gain(c, 0.06)).connect(out);
    const stop = every(2500, 8000, () => tone(c, out, "sine", 2200 + Math.random() * 1500, 2100, 0.35, 0.03));
    return () => (s.stop(), p.stop(), stop());
  },
  office(c, out) {
    const p = loop(c, "pink");
    p.connect(filter(c, "lowpass", 900)).connect(gain(c, 0.25)).connect(out);
    const hum = c.createOscillator();
    hum.frequency.value = 100;
    hum.connect(gain(c, 0.012)).connect(out);
    hum.start();
    // Typing comes in bursts.
    let typing = 0;
    const keys = every(60, 160, () => {
      if (typing > 0) {
        typing--;
        burst(c, out, 3000 + Math.random() * 2000, 0.025, 0.08, "highpass");
      } else if (Math.random() < 0.04) typing = 8 + Math.floor(Math.random() * 30);
    });
    return () => (p.stop(), hum.stop(), keys());
  },
  lofi(c, out) {
    const chords = [
      [261.63, 329.63, 392.0, 493.88],
      [220.0, 261.63, 329.63, 392.0],
      [174.61, 220.0, 261.63, 329.63],
      [196.0, 246.94, 293.66, 349.23],
    ];
    const lp = filter(c, "lowpass", 1100);
    const pad = gain(c, 0.08);
    lp.connect(pad).connect(out);
    let i = 0;
    const play = () => {
      const t = c.currentTime;
      for (const f of chords[i % chords.length]) {
        const o = c.createOscillator();
        o.type = "triangle";
        o.frequency.value = f / 2;
        o.detune.value = (Math.random() - 0.5) * 12;
        const g = gain(c, 0);
        g.gain.setValueAtTime(0, t);
        g.gain.linearRampToValueAtTime(0.5, t + 0.6);
        g.gain.linearRampToValueAtTime(0, t + 4.2);
        o.connect(g).connect(lp);
        o.start(t);
        o.stop(t + 4.3);
      }
      i++;
    };
    play();
    const id = window.setInterval(play, 4000);
    const crackle = every(40, 400, () => burst(c, out, 4000, 0.008, 0.06, "highpass"));
    const s = loop(c, "pink");
    s.connect(filter(c, "bandpass", 3000, 0.5)).connect(gain(c, 0.015)).connect(out);
    return () => (window.clearInterval(id), crackle(), s.stop());
  },
  fireworks(c, out) {
    const s = loop(c, "brown");
    s.connect(filter(c, "lowpass", 300)).connect(gain(c, 0.08)).connect(out);
    const crackles = new Set<number>();
    const stop = every(3000, 9000, () => {
      burst(c, out, 90, 1.6, 0.9, "lowpass");
      let n = 0;
      const crackle = window.setInterval(() => {
        burst(c, out, 2500 + Math.random() * 2500, 0.03, 0.05);
        if (++n > 18) {
          window.clearInterval(crackle);
          crackles.delete(crackle);
        }
      }, 60);
      crackles.add(crackle);
    });
    return () => {
      stop();
      for (const id of crackles) window.clearInterval(id);
      crackles.clear();
      s.stop();
    };
  },
  whispers(c, out) {
    const p = loop(c, "pink");
    const g = gain(c, 0.15);
    p.connect(filter(c, "bandpass", 2200, 1.5)).connect(g).connect(out);
    const stop = every(120, 380, () => {
      const t = c.currentTime;
      g.gain.cancelScheduledValues(t);
      g.gain.linearRampToValueAtTime(0.05 + Math.random() * 0.35, t + 0.1);
    });
    return () => (p.stop(), stop());
  },
  waves(c, out) {
    const s = loop(c, "brown");
    const swell = gain(c, 0.35);
    s.connect(filter(c, "lowpass", 1100)).connect(swell).connect(out);
    const lfo = c.createOscillator();
    lfo.frequency.value = 0.085;
    const depth = gain(c, 0.3);
    lfo.connect(depth).connect(swell.gain);
    lfo.start();
    const p = loop(c, "white");
    const foam = gain(c, 0.0);
    p.connect(filter(c, "highpass", 2500)).connect(foam).connect(out);
    const fdepth = gain(c, 0.04);
    lfo.connect(fdepth).connect(foam.gain);
    return () => (s.stop(), p.stop(), lfo.stop());
  },
};

export function toggleSound(id: SoundId) {
  const { ctx: c, master: m } = audio();
  void c.resume();
  const stop = running.get(id);
  if (stop) {
    stop();
    running.delete(id);
  } else {
    const bus = gain(c, 0);
    bus.connect(m);
    bus.gain.linearRampToValueAtTime(1, c.currentTime + 1.2);
    const stopGen = GENS[id](c, bus);
    running.set(id, () => {
      const t = c.currentTime;
      bus.gain.cancelScheduledValues(t);
      bus.gain.setValueAtTime(bus.gain.value, t);
      bus.gain.linearRampToValueAtTime(0, t + 0.8);
      window.setTimeout(() => (stopGen(), bus.disconnect()), 900);
    });
  }
  soundState.set((s) => ({ ...s, on: [...running.keys()] }));
}

export function setVolume(v: number) {
  if (master && ctx) master.gain.setTargetAtTime(v, ctx.currentTime, 0.05);
  soundState.set((s) => ({ ...s, volume: v }));
}

/** Fade everything out after `minutes` (0 cancels). */
export function fadeOutIn(minutes: number) {
  window.clearTimeout(fadeTimer);
  if (!minutes) {
    soundState.set((s) => ({ ...s, fadeMinutes: 0, fadeAt: null }));
    return;
  }
  const at = Date.now() + minutes * 60_000;
  soundState.set((s) => ({ ...s, fadeMinutes: minutes, fadeAt: at }));
  fadeTimer = window.setTimeout(() => {
    for (const id of [...running.keys()]) toggleSound(id);
    soundState.set((s) => ({ ...s, fadeMinutes: 0, fadeAt: null }));
  }, minutes * 60_000);
}
