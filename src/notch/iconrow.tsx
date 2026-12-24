import { ChevronUp } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { api } from "../lib/api";
import { panelById } from "./panels";

/** Long enough that crossing More on the way to an icon doesn't open it. */
const OPEN_MS = 90;
/** Forgives a pointer that cuts a corner on its way up to the second line. */
const CLOSE_MS = 220;
/** More pinned than this and the icons shrink to fit. */
const ROOMY = 18;
/** Icons across in the second line (also in notch.css). */
const ACROSS = 8;
/** Pointer travel before a press becomes a drag. */
const START_PX = 5;
/** Neighbours making room, and the icon settling once let go. */
const GLIDE_MS = 250;
const GLIDE = "cubic-bezier(0.25, 1, 0.5, 1)";
/** The carried icon's tile, in px. */
const TILE = 48;

type Order = { row: string[]; rest: string[] };
type Carry = Order & { id: string; settling: boolean };

const still = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const insert = (list: string[], at: number, id: string) => [...list.slice(0, at), id, ...list.slice(at)];
const same = (a: Order, b: Order) => a.row.join() === b.row.join() && a.rest.join() === b.rest.join();

/** The row along the bottom of the board: the pinned panels, then More.
 *  Pointing at More lifts the other panels up as a second line, so any panel
 *  is still one click away. A tap, a click or the keyboard opens it too.
 *
 *  Any icon can be dragged along the row, into More or out of it: it lifts off
 *  under the pointer, the others glide apart to show where it will land, and
 *  it settles there when let go. Esc puts it back. Pointer events rather than
 *  the browser's own drag and drop, which Windows gives to file drops. */
export function IconRow({
  row,
  rest,
  current,
  live,
  onPanel,
  onArrange,
}: {
  row: string[];
  rest: string[];
  current: string | null;
  live: Set<string>;
  onPanel: (id: string) => void;
  onArrange: (row: string[], rest: string[]) => void;
}) {
  const [open, setOpen] = useState(false);
  const [carry, setCarry] = useState<Carry | null>(null);
  const timer = useRef(0);
  const nav = useRef<HTMLElement>(null);
  const line = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLButtonElement>(null);
  const ghost = useRef<HTMLDivElement>(null);
  const pressedBy = useRef("");
  const carryRef = useRef(carry);
  carryRef.current = carry;
  /** Where the carried tile's middle is, inside the row's own space. */
  const at = useRef({ x: 0, y: 0 });
  /** Ends the press or drag in progress. */
  const stop = useRef<(() => void) | null>(null);
  /** Where everything was on screen just before the order changed. */
  const from = useRef<Map<string, DOMRect> | null>(null);
  const lineFrom = useRef(0);

  const after = (ms: number, to: boolean) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(to), ms);
  };
  const now = (to: boolean) => {
    window.clearTimeout(timer.current);
    setOpen(to);
  };
  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      stop.current?.();
    },
    [],
  );

  const shown: Order = carry ?? { row, rest };

  // ---- the others make room: each starts from where it was seen last (even
  // halfway through an earlier glide) and slides to its new place.
  const remember = () => {
    const seen = new Map<string, DOMRect>();
    nav.current?.querySelectorAll<HTMLElement>("[data-glide]").forEach((e) => seen.set(e.dataset.glide!, e.getBoundingClientRect()));
    from.current = seen;
    lineFrom.current = line.current?.offsetHeight ?? 0;
  };
  const key = `${shown.row.join()}|${shown.rest.join()}`;
  useLayoutEffect(() => {
    const seen = from.current;
    from.current = null;
    if (!seen || still()) return;
    nav.current?.querySelectorAll<HTMLElement>("[data-glide]").forEach((e) => {
      const old = seen.get(e.dataset.glide!);
      e.getAnimations().forEach((a) => a.id === "glide" && a.cancel());
      if (!old || e.classList.contains("carried")) return;
      const box = e.getBoundingClientRect();
      const [dx, dy] = [old.left - box.left, old.top - box.top];
      if (Math.abs(dx) + Math.abs(dy) < 0.5) return;
      e.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], { id: "glide", duration: GLIDE_MS, easing: GLIDE });
    });
    // One line of icons more or fewer: the panel behind them grows, not jumps.
    const h = line.current?.offsetHeight ?? 0;
    if (h && lineFrom.current && h !== lineFrom.current) {
      line.current?.querySelector(".more-back")?.animate([{ transform: `scaleY(${lineFrom.current / h})` }, { transform: "none" }], { duration: GLIDE_MS, easing: GLIDE });
    }
  }, [key]);

  // ---- the carried icon
  const place = useCallback(() => {
    if (ghost.current) ghost.current.style.transform = `translate(${at.current.x - TILE / 2}px, ${at.current.y - TILE / 2}px)`;
  }, []);
  useLayoutEffect(() => {
    if (carry && !carry.settling) place();
  }, [carry, place]);

  /** The order if the icon were let go at x, y (the row's own space). Reads
   *  the settled layout, so icons still gliding don't confuse it. */
  const orderAt = (c: Carry, x: number, y: number): Order => {
    const row = c.row.filter((i) => i !== c.id);
    const rest = c.rest.filter((i) => i !== c.id);
    const box = line.current;
    // Home stays in the row, so there's always a way back to it.
    if (y < 0 && box && c.id !== "home") {
      const cell = box.querySelector<HTMLElement>(".more-btn");
      const pad = 8;
      const h = (cell?.offsetHeight ?? 52) + 2;
      const col = Math.min(ACROSS - 1, Math.max(0, Math.floor(((x - 12) / (box.clientWidth - 24)) * ACROSS)));
      const down = Math.max(0, Math.floor((y + box.offsetHeight - pad) / h));
      return { row, rest: insert(rest, Math.min(rest.length, down * ACROSS + col), c.id) };
    }
    const first = nav.current?.querySelector<HTMLElement>(".dock-btn");
    if (!first) return { row: [c.id], rest };
    const step = first.offsetWidth + 1;
    // The row is centred: joining it moves its start half an icon to the left.
    const left = first.offsetLeft - (c.row.length === row.length ? step / 2 : 0);
    const k = Math.floor((x - left) / step);
    return { row: insert(row, Math.min(row.length, Math.max(0, k)), c.id), rest };
  };

  const press = (e: ReactPointerEvent, id: string) => {
    if (e.button !== 0 || !e.isPrimary || (carryRef.current && !carryRef.current.settling)) return;
    // Picked up again before the last one settled: that one is done.
    carryRef.current = null;
    setCarry(null);
    const box = nav.current!;
    const start = { x: e.clientX, y: e.clientY };
    const pointer = e.pointerId;
    const mouse = e.pointerType === "mouse";
    let moving = false;

    const follow = (ev: PointerEvent) => {
      const r = box.getBoundingClientRect();
      const board = box.parentElement!.getBoundingClientRect();
      // The board clips what leaves it: keep the whole tile in sight.
      const inside = (v: number, lo: number, hi: number) => Math.min(hi - TILE / 2 - 2, Math.max(lo + TILE / 2 + 2, v));
      at.current = { x: inside(ev.clientX, board.left, board.right) - r.left, y: inside(ev.clientY, board.top, board.bottom) - r.top };
      return { x: ev.clientX - r.left, y: ev.clientY - r.top };
    };
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return;
      if (!moving) {
        if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < START_PX) return;
        moving = true;
        // Held by the row, which stays put while icons change places.
        box.setPointerCapture(pointer);
        void api.notchArranging(true).catch(() => {});
        follow(ev);
        remember();
        now(true);
        const c = { row, rest, id, settling: false };
        carryRef.current = c;
        setCarry(c);
        return;
      }
      const c = carryRef.current;
      if (!c) return;
      const p = follow(ev);
      place();
      const next = orderAt(c, p.x, p.y);
      if (same(next, c)) return;
      remember();
      carryRef.current = { ...c, ...next };
      setCarry(carryRef.current);
    };
    const end = (keep: boolean) => {
      stop.current?.();
      const c = carryRef.current;
      if (!moving || !c) return;
      const to = keep ? c : { row, rest };
      if (!keep) remember();
      if (keep && !same(to, { row, rest })) onArrange(to.row, to.rest);
      carryRef.current = { id, row: to.row, rest: to.rest, settling: true };
      setCarry(carryRef.current);
      if (mouse && !box.matches(":hover")) after(CLOSE_MS + GLIDE_MS, false);
    };
    const up = (ev: PointerEvent) => ev.pointerId === pointer && end(true);
    const cancel = (ev: PointerEvent) => ev.pointerId === pointer && end(false);
    const esc = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape" || !moving) return;
      ev.preventDefault();
      ev.stopPropagation();
      end(false);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", esc, true);
    stop.current = () => {
      stop.current = null;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", esc, true);
      if (moving) void api.notchArranging(false).catch(() => {});
    };
  };

  // ---- let go: the tile flies to the gap it left open, then becomes the icon
  const settling = carry?.settling;
  useLayoutEffect(() => {
    if (!settling) return;
    const done = () => {
      carryRef.current = null;
      setCarry(null);
    };
    const slot = nav.current?.querySelector<HTMLElement>(".carried");
    const g = ghost.current;
    if (!slot || !g || still()) return done();
    const r = nav.current!.getBoundingClientRect();
    const icon = slot.querySelector("svg")!.getBoundingClientRect();
    const [x, y] = [icon.left + icon.width / 2 - r.left, icon.top + icon.height / 2 - r.top];
    const fly = g.animate([{ transform: g.style.transform }, { transform: `translate(${x - TILE / 2}px, ${y - TILE / 2}px)` }], { duration: GLIDE_MS, easing: GLIDE, fill: "forwards" });
    fly.onfinish = done;
    return () => {
      fly.onfinish = null;
    };
  }, [settling]);

  const inRest = current != null && shown.rest.includes(current);
  const button = (id: string, kind: "dock-btn" | "more-btn") => {
    const x = panelById(id);
    if (!x) return null;
    return (
      <button
        key={id}
        data-glide={id}
        className={`${kind} ${id === current ? "on" : ""} ${carry?.id === id ? "carried" : ""}`}
        onPointerDown={(e) => press(e, id)}
        onClick={() => {
          // The end of a drag is not a click.
          if (carryRef.current) return;
          now(false);
          // This button is about to go: don't leave the keyboard nowhere.
          if (kind === "more-btn") more.current?.focus();
          onPanel(id);
        }}
        aria-label={x.title}
        aria-current={id === current ? "page" : undefined}
        data-tip={kind === "dock-btn" && !carry ? x.title : undefined}
      >
        <x.icon />
        {kind === "more-btn" && <span>{x.short ?? x.title}</span>}
        {live.has(id) && <i className="dock-lamp" aria-hidden />}
      </button>
    );
  };

  const held = carry && panelById(carry.id);
  return (
    <nav
      ref={nav}
      className={`dock ${shown.row.length > ROOMY ? "tight" : ""} ${carry ? "arranging" : ""}`}
      aria-label="Panels"
      onPointerEnter={() => open && now(true)}
      onPointerLeave={(e) => e.pointerType === "mouse" && !carryRef.current && after(CLOSE_MS, false)}
      onBlur={(e) => e.relatedTarget && !carryRef.current && !e.currentTarget.contains(e.relatedTarget) && now(false)}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.preventDefault();
        now(false);
        more.current?.focus();
      }}
    >
      {shown.row.map((id) => button(id, "dock-btn"))}
      {(shown.rest.length > 0 || carry) && (
        <>
          <button
            ref={more}
            data-glide="more"
            className={`dock-more ${inRest ? "on" : ""} ${open ? "open" : ""}`}
            aria-expanded={open}
            aria-label="More panels"
            onPointerEnter={(e) => e.pointerType === "mouse" && !open && after(OPEN_MS, true)}
            onPointerDown={(e) => (pressedBy.current = e.pointerType)}
            // Pointing already opened it, so a mouse click must not close it
            // again. A tap or the keyboard (detail 0) switches it.
            onClick={(e) => now((e.detail > 0 && pressedBy.current === "mouse") || !open)}
          >
            More
            <ChevronUp aria-hidden />
            {!open && shown.rest.some((id) => live.has(id)) && <i className="dock-lamp" aria-hidden />}
          </button>
          {open && (
            <div className="more-line" ref={line}>
              <i className="more-back" aria-hidden />
              {shown.rest.map((id) => button(id, "more-btn"))}
              {!shown.rest.length && <span className="more-empty">Drop an icon here to keep it out of the row</span>}
            </div>
          )}
        </>
      )}
      {held && (
        <div ref={ghost} className={`carry ${carry.settling ? "settling" : ""}`} aria-hidden>
          <held.icon />
        </div>
      )}
    </nav>
  );
}
