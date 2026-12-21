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
      fit = Math.max(1, Math.floor(width / dot));
      canvas.width = Math.round(fit * dot * dpr);
      canvas.height = Math.round(7 * dot * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    const overflow = () => cols.length > fit;
    const moving = () => !still && (effect !== "static" || overflow());

    const lit = (x: number, y: number, fill: string, alpha = 1) => {
      const cx = x * dot + dot / 2;
      const cy = y * dot + dot / 2;
      ctx.globalAlpha = 0.22 * alpha;
      ctx.fillStyle = fill;
      ctx.beginPath();
      ctx.arc(cx, cy, dot * 0.62, 0, Math.PI * 2);
      ctx.fill();
      ctx.globalAlpha = alpha;
      ctx.beginPath();
      ctx.arc(cx, cy, dot * 0.36, 0, Math.PI * 2);
      ctx.fill();
      ctx.globalAlpha = 1;
    };

    const draw = (now: number) => {
      const t = (now - start) / 1000;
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
      } else if (!still && effect === "bounce" && cols.length < fit) {
        const room = fit - cols.length;
        const p = (t * speed) % (room * 2 || 1);
        shift = Math.floor(p < room ? p : room * 2 - p);
      } else if (align === "center" && cols.length < fit) {
        shift = Math.floor((fit - cols.length) / 2);
      }
      // Smooth effects change every frame; 30 a second is plenty for dots.
      const smooth = !still && (effect === "wave" || effect === "pulse" || effect === "rainbow" || effect === "sparkle");
      const key = `${shift}|${smooth ? Math.floor(t * (effect === "sparkle" ? 12 : 30)) : ""}`;
      if (key === last) {
        if (moving()) raf = requestAnimationFrame(draw);
        return;
      }
      last = key;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      const pulse = effect === "pulse" && !still ? 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * 4)) : 1;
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
            lit(x, y, fill, a);
          } else {
            ctx.fillStyle = off;
            ctx.beginPath();
            ctx.arc(x * dot + dot / 2, y * dot + dot / 2, dot * 0.3, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
      if (moving()) raf = requestAnimationFrame(draw);
    };

    resize();
    draw(performance.now());
    const redraw = () => {
      cancelAnimationFrame(raf);
      last = "";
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
