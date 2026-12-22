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
  /** Size the sign to its text instead of its container, so it never crawls. */
  fit?: boolean;
};

/** Longest strip of crawling text kept as a picture, in pixels. */
const TAPE_MAX = 8192;

const reduced = () => typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

function cssVar(el: Element, name: string, fallback: string) {
  return getComputedStyle(el).getPropertyValue(name).trim() || fallback;
}

/**
 * Dot-matrix sign drawn on a canvas. Static text that doesn't fit crawls
 * left one column at a time, the way indicator boards do, pausing at the
 * start of each pass.
 */
export function Led({ text, dot = 3, color, effect = "static", speed = 22, align = "left", className, label, frozen, fit }: Props) {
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
    const still = frozen || reduced();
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

    // Crawling text is the same picture sliding by, so its whole length is
    // drawn once and copied into place at each step: drawing every dot again,
    // 22 times a second, kept the graphics chip busy. Dots don't always land
    // on whole pixels, so there's one copy for each way they can fall.
    const tapes = new Map<number, HTMLCanvasElement>();
    const tape = (phase: number) => {
      const key = Math.round(phase * 1000);
      const had = tapes.get(key);
      if (had) return had;
      const dpr = window.devicePixelRatio || 1;
      const span = cols.length + gap;
      const wide = Math.ceil(span * dot * dpr) + 1;
      // Too long, or a size that never repeats: draw it dot by dot instead.
      if (wide > TAPE_MAX || tapes.size >= 8) return null;
      const c = document.createElement("canvas");
      c.width = wide;
      c.height = canvas.height;
      const to = c.getContext("2d");
      if (!to) return null;
      to.setTransform(dpr, 0, 0, dpr, phase, 0);
      const dark = new Path2D();
      const bright = new Path2D();
      const spots: [number, number][] = [];
      for (let x = 0; x < span; x++) {
        for (let y = 0; y < 7; y++) {
          const isOn = !!cols[x]?.[y];
          put(isOn ? bright : dark, x, y, dot * (isOn ? 0.36 : 0.3));
          if (isOn) spots.push([x, y]);
        }
      }
      to.fillStyle = off;
      to.fill(dark);
      for (const [x, y] of spots) lit(to, x, y, on, 1, false);
      to.fillStyle = on;
      to.fill(bright);
      tapes.set(key, c);
      return c;
    };
    const slide = (step: number) => {
      const dpr = window.devicePixelRatio || 1;
      const pitch = dot * dpr;
      const span = cols.length + gap;
      const end = Math.round(fit * pitch);
      // Each pass of the text starts `span` columns after the one before.
      const parts: [HTMLCanvasElement, number][] = [];
      for (let col = -(step % span); col < fit; col += span) {
        const x = col * pitch;
        const px = Math.floor(x + 1e-6);
        const t = tape(Math.max(0, x - px));
        if (!t) return false;
        parts.push([t, px]);
      }
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      for (const [t, px] of parts) if (px < end) ctx.drawImage(t, px, 0);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      return true;
    };

    // Come back when the picture next changes, not on every screen refresh:
    // even a frame that draws nothing keeps the whole notch being redrawn.
    const again = (seconds: number) => {
      if (!moving()) return;
      timer = window.setTimeout(() => (raf = requestAnimationFrame(draw)), Math.max(0, seconds * 1000));
    };

    const draw = (now: number) => {
      const t = (now - start) / 1000;
      // Seconds until the text moves again.
      let next = 1 / speed;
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
        shift = Math.floor(p < room ? p : room * 2 - p);
      } else if (align === "center" && cols.length < fit) {
        shift = Math.floor((fit - cols.length) / 2);
      }
      // Smooth effects change every frame; 30 a second is plenty for dots.
      const smooth = !still && (effect === "wave" || effect === "pulse" || effect === "rainbow" || effect === "sparkle");
      const fps = effect === "sparkle" ? 12 : 30;
      if (smooth) next = Math.min(next, 1 / fps);
      const key = `${shift}|${smooth ? Math.floor(t * fps) : ""}`;
      if (key === last) {
        again(next);
        return;
      }
      last = key;
      if (scrolling && !still && (effect === "static" || effect === "scroll") && slide(-shift)) {
        again(next);
        return;
      }
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      const pulse = effect === "pulse" && !still ? 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * 4)) : 1;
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
  }, [text, dot, color, effect, speed, align, frozen]);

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
