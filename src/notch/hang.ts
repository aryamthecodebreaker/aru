// Dragging the pill along the top edge. Rust moves the window while the
// button is held (notch.rs); this side starts the drag and animates the sign:
// carried, it drops onto two wires and swings with the window's speed; let go,
// it springs back up to the edge and the lamp flashes.

import { useEffect, useRef, useState, type PointerEvent } from "react";
import { api } from "../lib/api";
import { useEvent } from "../lib/hooks";

/** Pointer travel before a press becomes a drag. */
const START_PX = 4;
/** Furthest the sign tilts, in degrees. */
const MAX_TILT = 7;
/** How far the sign drops on its wires while carried, in px. */
const LIFT = 10;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Where a press can pick the notch up: the pill, or the board's header bar. */
const GRAB = ".pill-face, .board-head";
const NOT_GRAB = "button, input, select, textarea, a, [role=switch]";

export function useHang(mode: string) {
  const ref = useRef<HTMLDivElement>(null);
  const [carried, setCarried] = useState(false);
  const [landed, setLanded] = useState(false);
  const press = useRef<{ screenX: number; x: number } | null>(null);
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const m = useRef({ carried: false, tilt: 0, tv: 0, lift: 0, lv: 0, vx: 0, lastX: 0, lastT: 0, raf: 0, dragX: null as number | null });
  const landedTimer = useRef<number | undefined>(undefined);

  const frame = (t: number) => {
    const s = m.current;
    const el = ref.current;
    if (!el) return void (s.raf = 0);
    // Speed of the window itself, in logical px per ms, smoothed. Rust reports
    // where it moved the window; window.screenX is the fallback.
    const x = s.dragX ?? window.screenX;
    const dt = s.lastT ? t - s.lastT : 16;
    s.vx = s.vx * 0.7 + (dt > 0 ? (x - s.lastX) / dt : 0) * 0.3;
    s.lastX = x;
    s.lastT = t;
    // Moving right, the bottom lags left: a clockwise (positive) tilt. Only
    // the pill swings; a pinned board is carried level.
    const tilt = s.carried && modeRef.current === "pill" ? clamp(s.vx * 9, -MAX_TILT, MAX_TILT) : 0;
    s.tv = s.tv * 0.8 + (tilt - s.tilt) * 0.09;
    s.tilt += s.tv;
    s.lv = s.lv * 0.72 + ((s.carried ? LIFT : 0) - s.lift) * 0.16;
    s.lift += s.lv;
    const still = !s.carried && Math.abs(s.tilt) + Math.abs(s.tv) + Math.abs(s.lift) + Math.abs(s.lv) < 0.03;
    if (still) {
      el.style.transform = "";
      el.style.removeProperty("--lift");
      s.raf = 0;
      s.lastT = 0;
      return;
    }
    el.style.transform = `translateY(${s.lift.toFixed(2)}px) rotate(${s.tilt.toFixed(2)}deg)`;
    el.style.setProperty("--lift", Math.max(0, s.lift).toFixed(2));
    s.raf = requestAnimationFrame(frame);
  };
  const kick = () => {
    const s = m.current;
    if (s.raf || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    s.lastX = s.dragX ?? window.screenX;
    s.raf = requestAnimationFrame(frame);
  };
  useEffect(
    () => () => {
      cancelAnimationFrame(m.current.raf);
      window.clearTimeout(landedTimer.current);
    },
    [],
  );

  const drop = () => {
    press.current = null;
    m.current.carried = false;
    m.current.dragX = null;
    setCarried(false);
  };

  useEvent<number>("notch:drag", (x) => {
    // First report: start measuring from here, not from window.screenX.
    if (m.current.dragX == null) m.current.lastX = x;
    m.current.dragX = x;
  });

  useEvent<string>("notch:land", () => {
    // A small knock against the edge as it lands.
    m.current.lv -= 1.2;
    kick();
    setLanded(true);
    window.clearTimeout(landedTimer.current);
    landedTimer.current = window.setTimeout(() => setLanded(false), 700);
  });

  const handlers = {
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      const t = e.target as HTMLElement;
      if (e.button !== 0 || !t.closest(GRAB) || t.closest(NOT_GRAB)) return;
      press.current = { screenX: e.screenX, x: e.clientX };
      // Captured on the wrapper, which stays mounted when the board folds away.
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: PointerEvent<HTMLElement>) => {
      if (press.current == null || m.current.carried) return;
      if (Math.abs(e.screenX - press.current.screenX) < START_PX) return;
      m.current.carried = true;
      setCarried(true);
      kick();
      api.notchDragStart(press.current.x).catch(drop);
    },
    onPointerUp: () => {
      // A press on the pill that never moved is a click: open the board now.
      if (press.current != null && !m.current.carried && modeRef.current === "pill") void api.notchOpen();
      drop();
    },
    onLostPointerCapture: drop,
  };

  return { ref, carried, landed, handlers };
}
