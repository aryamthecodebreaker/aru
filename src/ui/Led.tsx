import { useEffect, useRef } from "react";
import { columns } from "../lib/ledfont";

export type LedEffect = "static" | "scroll" | "bounce" | "wave" | "sparkle" | "pulse" | "rainbow";

type Props = {
  text: string;
  /** Dot pitch in CSS px; the sign is 7 dots tall. */
  dot?: number;
  color?: string;
  effect?: LedEffect;
  /** Columns per second when moving. */
  speed?: number;
  align?: "left" | "center";
  className?: string;
  /** Read by screen readers instead of the dots. */
  label?: string;
  /** Never move, even when the text overflows (e.g. a paused track). */
  frozen?: boolean;
  /** Hold still unless the text is too long to read without crawling. */
  calm?: boolean;
  /** Size the sign to its text instead of its container, so it never crawls. */
  fit?: boolean;
};

/** Longest strip of crawling text kept as a picture, in pixels. */
const TAPE_MAX = 8192;
/** Columns in one whole turn of the rainbow, at 9 degrees each. */
const TURN = 40;
/** How often each effect changes, a second. The rainbow moves on by a whole
    column each time (90 degrees a second), like everything else on the sign. */
const FPS: Partial<Record<LedEffect, number>> = { rainbow: 10, pulse: 15, wave: 20, sparkle: 12 };

const reduced = () => typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

function cssVar(el: Element, name: string, fallback: string) {
  return getComputedStyle(el).getPropertyValue(name).trim() || fallback;
}

/**
 * Dot-matrix sign drawn on a canvas. Static text that doesn't fit crawls
 * left one column at a time, the way indicator boards do, pausing at the
 * start of each pass.
 */
export function Led({ text, dot = 3, color, effect = "static", speed = 22, align = "left", className, label, frozen, calm, fit }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    // Canvas can't read `var(--x)`; resolve it against the element first.
    const v = color?.match(/^var\((--[\w-]+)\)$/);
    const on = v ? cssVar(canvas, v[1], "#85858e") : (color ?? cssVar(canvas, "--led-on", "#ffb23f"));
    const off = cssVar(canvas, "--led-off", "#2a2118");
    const cols = columns(text);
    const held = frozen || reduced();
    let still = held;
    let raf = 0;
    let timer = 0;
    let width = 0;
    let fit = 0;
    const gap = 10;
    const start = performance.now();
    // What the last frame showed. A crawl moves one column at a time (about
    // 22 a second), so most animation frames would redraw the same picture;
    // skipping those keeps a scrolling notch off the CPU and GPU.
    let last = "";

    const resize = () => {
      const dpr = window.devicePixelRatio || 1;
      width = canvas.clientWidth;
      // clientWidth is rounded, so a sign sized to its text can read as up to
      // half a pixel too narrow: without this it would crawl for no reason.
      fit = Math.max(1, Math.floor((width + 0.5) / dot));
      still = held || (!!calm && !overflow());
      canvas.width = Math.round(fit * dot * dpr);
      canvas.height = Math.round(7 * dot * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    const overflow = () => cols.length > fit;
    const moving = () => !still && (effect !== "static" || overflow());

    const lit = (ctx: CanvasRenderingContext2D, x: number, y: number, fill: string, alpha: number, middle: boolean) => {
      const cx = x * dot + dot / 2;
      const cy = y * dot + dot / 2;
      ctx.globalAlpha = 0.22 * alpha;
      ctx.fillStyle = fill;
      ctx.beginPath();
      ctx.arc(cx, cy, dot * 0.62, 0, Math.PI * 2);
      ctx.fill();
      if (middle) {
        ctx.globalAlpha = alpha;
        ctx.beginPath();
        ctx.arc(cx, cy, dot * 0.36, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    };

    const put = (path: Path2D, x: number, y: number, r: number) => {
      const cx = x * dot + dot / 2;
      const cy = y * dot + dot / 2;
      path.moveTo(cx + r, cy);
      path.arc(cx, cy, r, 0, Math.PI * 2);
    };

    // Moving text is mostly the same dots again, so the sign is drawn once and
    // copied into place at each step: drawing every dot again, up to 30 times
    // a second, kept the graphics chip busy. Lit and unlit dots are apart so
    // an effect can dim or colour the lit ones. Dots don't always land on
    // whole pixels, so there's one copy for each way they can fall.
    type Tape = { lit: HTMLCanvasElement; dark: HTMLCanvasElement };
    const tapes = new Map<number, Tape>();
    let hues: HTMLCanvasElement | null = null;
    const sheet = (wide: number, tall: number, phase = 0) => {
      const c = document.createElement("canvas");
      c.width = wide;
      c.height = tall;
      const to = c.getContext("2d");
      const dpr = window.devicePixelRatio || 1;
      to?.setTransform(dpr, 0, 0, dpr, phase, 0);
      return to;
    };
    /** `span` columns of the sign, with the text starting at column `from`. */
    const tape = (phase: number, span: number, from: number) => {
      const key = Math.round(phase * 1000);
      const had = tapes.get(key);
      if (had) return had;
      const wide = Math.ceil(span * dot * (window.devicePixelRatio || 1)) + 1;
      // Too long, or a size that never repeats: draw it dot by dot instead.
      if (wide > TAPE_MAX || tapes.size >= 8) return null;
      const front = sheet(wide, canvas.height, phase);
      const back = sheet(wide, canvas.height, phase);
      if (!front || !back) return null;
      const dark = new Path2D();
      const bright = new Path2D();
      for (let x = 0; x < span; x++) {
        for (let y = 0; y < 7; y++) {
          if (!cols[x - from]?.[y]) {
            put(dark, x, y, dot * 0.3);
            continue;
          }
          lit(front, x, y, on, 1, false);
          put(bright, x, y, dot * 0.36);
        }
      }
      back.fillStyle = off;
      back.fill(dark);
      front.fillStyle = on;
      front.fill(bright);
      const made = { lit: front.canvas, dark: back.canvas };
      tapes.set(key, made);
      return made;
    };
    /** Every column's rainbow colour, with one spare turn to slide through. */
    const rainbow = () => {
      if (hues) return hues;
      const to = sheet(Math.ceil((fit + TURN) * dot * (window.devicePixelRatio || 1)), 1);
      if (!to) return null;
      for (let x = 0; x < fit + TURN; x++) {
        to.fillStyle = `hsl(${(x * 9) % 360} 95% 62%)`;
        to.fillRect(x * dot, 0, dot, 1);
      }
      return (hues = to.canvas);
    };
    /** Copies the sign into place; false when it has to be drawn dot by dot. */
    const stamp = (shift: number, crawl: boolean, alpha: number, turn: number | null) => {
      const pitch = dot * (window.devicePixelRatio || 1);
      const span = crawl ? cols.length + gap : fit;
      const parts: [Tape, number][] = [];
      // Each pass of crawling text starts `span` columns after the one before.
      for (let col = crawl ? shift % span : 0; col < fit; col += span) {
        const x = col * pitch;
        const px = Math.floor(x + 1e-6);
        const t = tape(Math.max(0, x - px), span, crawl ? 0 : shift);
        if (!t) return false;
        parts.push([t, px]);
      }
      const colours = turn == null ? null : rainbow();
      if (turn != null && !colours) return false;
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.globalAlpha = alpha;
      for (const [t, px] of parts) ctx.drawImage(t.lit, px, 0);
      ctx.globalAlpha = 1;
      if (colours && turn != null) {
        ctx.globalCompositeOperation = "source-in";
        ctx.drawImage(colours, (turn % TURN) * pitch, 0, canvas.width, 1, 0, 0, canvas.width, canvas.height);
      }
      ctx.globalCompositeOperation = "destination-over";
      for (const [t, px] of parts) ctx.drawImage(t.dark, px, 0);
      ctx.restore();
      return true;
    };

    // Come back when the picture next changes, not on every screen refresh:
    // even a frame that draws nothing keeps the whole notch being redrawn.
    const again = (seconds: number) => {
      if (!moving() || seconds === Infinity) return;
      // Not the frame's own time: that can be from just before the timer went
      // off, when the step isn't due yet, and then every step took two or
      // three frames instead of one. The extra ms is for timers a hair early.
      timer = window.setTimeout(() => (raf = requestAnimationFrame(() => draw(performance.now()))), Math.max(0, seconds * 1000) + 1);
    };

    const draw = (now: number) => {
      const t = (now - start) / 1000;
      // Seconds until the picture changes: never, unless something below moves it.
      let next = Infinity;
      // Offset of the text's first column from the left edge.
      let shift = 0;
      const span = cols.length + gap;
      // Anything too long to fit crawls, whatever the effect (except bounce,
      // which only makes sense when there's room to move).
      const scrolling = effect === "scroll" || (effect !== "bounce" && overflow());
      if (!still && scrolling) {
        // Pause ~1.2s at the start of each pass.
        const pause = 1.2;
        const pass = span / speed + pause;
        const p = t % pass;
        const step = p < pause ? 0 : Math.floor((p - pause) * speed);
        shift = -step;
        next = (p < pause ? pause : pause + (step + 1) / speed) - p;
      } else if (!still && effect === "bounce" && cols.length < fit) {
        const room = fit - cols.length;
        const p = (t * speed) % (room * 2 || 1);
        next = 1 / speed;
        shift = Math.floor(p < room ? p : room * 2 - p);
      } else if (align === "center" && cols.length < fit) {
        shift = Math.floor((fit - cols.length) / 2);
      }
      // While text crawls, its effect changes along with each step instead of
      // in between, so the sign isn't drawn twice as often.
      const fps = still ? undefined : FPS[effect];
      const tick = fps ? Math.floor(t * fps + 1e-6) : 0;
      const crawling = !still && scrolling && shift < 0;
      if (fps && !crawling) next = Math.min(next, (tick + 1) / fps - t);
      const key = `${shift}|${crawling ? "" : tick}`;
      if (key === last) {
        again(next);
        return;
      }
      last = key;
      const pulse = effect === "pulse" && !still ? 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * 4)) : 1;
      const stamps = effect === "static" || effect === "scroll" || effect === "pulse" || effect === "rainbow";
      if (moving() && stamps && stamp(shift, scrolling, pulse, effect === "rainbow" ? tick : null)) {
        again(next);
        return;
      }
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      // One path for all the unlit dots, and one for the bright middles when
      // they share a colour: filling each dot by itself was most of the work.
      const plain = effect !== "rainbow" && effect !== "sparkle";
      const dark = new Path2D();
      const bright = new Path2D();
      const spots: [number, number, string, number][] = [];
      for (let x = 0; x < fit; x++) {
        let ci = x - shift;
        if (scrolling && !still) ci = ((ci % span) + span) % span;
        const col = ci >= 0 && ci < cols.length ? cols[ci] : null;
        const lift = effect === "wave" && !still ? Math.round(Math.sin(t * 5 + x * 0.35) * 1) : 0;
        for (let y = 0; y < 7; y++) {
          const sy = y - lift;
          const isOn = col ? (sy >= 0 && sy < 7 ? col[sy] : false) : false;
          if (isOn) {
            let fill = on;
            if (effect === "rainbow") fill = `hsl(${(x * 9 + t * 120) % 360} 95% 62%)`;
            let a = pulse;
            if (effect === "sparkle" && !still) a = Math.random() < 0.08 ? 0.35 : 1;
            spots.push([x, y, fill, a]);
            if (plain) put(bright, x, y, dot * 0.36);
          } else {
            put(dark, x, y, dot * 0.3);
          }
        }
      }
      ctx.fillStyle = off;
      ctx.fill(dark);
      for (const [x, y, fill, a] of spots) lit(ctx, x, y, fill, a, !plain);
      if (plain) {
        ctx.globalAlpha = pulse;
        ctx.fillStyle = on;
        ctx.fill(bright);
        ctx.globalAlpha = 1;
      }
      again(next);
    };

    resize();
    draw(performance.now());
    const redraw = () => {
      window.clearTimeout(timer);
      cancelAnimationFrame(raf);
      last = "";
      tapes.clear();
      hues = null;
      resize();
      draw(performance.now());
    };
    const ro = new ResizeObserver(redraw);
    ro.observe(canvas);
    // Moving the window to a monitor with another pixel ratio fires no
    // resize, so the canvas would keep the old backing size and look blurry.
    let dprQuery: MediaQueryList | undefined;
    const onDpr = () => {
      redraw();
      watchDpr();
    };
    const watchDpr = () => {
      dprQuery?.removeEventListener("change", onDpr);
      dprQuery = matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      dprQuery.addEventListener("change", onDpr);
    };
    watchDpr();
    return () => {
      window.clearTimeout(timer);
      cancelAnimationFrame(raf);
      ro.disconnect();
      dprQuery?.removeEventListener("change", onDpr);
    };
  }, [text, dot, color, effect, speed, align, frozen, calm]);

  return (
    <canvas
      ref={ref}
      className={`led ${className ?? ""}`}
      style={fit ? { height: dot * 7, width: columns(text).length * dot, maxWidth: "none" } : { height: dot * 7 }}
      role="img"
      aria-label={label ?? text}
    />
  );
}
