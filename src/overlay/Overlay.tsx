// The see-through window over each screen used by the screen and mouse
// tools (src-tauri/src/tools/screen_kit). It always draws the passive
// effects (click rings, crosshairs, spotlight, accent strip) and becomes
// interactive for the ruler, zoom and draw, cursor jump, text grab (on Linux) and window crop.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Copy, Eraser, Minus, MoveUpRight, Pencil, Square, Type, Undo2, type LucideIcon } from "lucide-react";
import { api, errText, on } from "../lib/api";
import { IS_LINUX, IS_MAC } from "../lib/platform";
import { besidePointer, clamp, findEdges, nearScreen, rectOf, screenToImage, toGlobal, toLocal, viewOrigin, type Mon } from "./geometry";

type Mode = { kind: "none" } | { kind: "ruler" } | { kind: "zoom" } | { kind: "jump" } | { kind: "text" } | { kind: "crop"; x: number; y: number; w: number; h: number; title: string };
type Fx = { rings: boolean; cross: boolean; spot: boolean; follow: boolean; accent: [string[], number] | null; accent_mon: number };
type Hello = { mon: Mon | null; mode: Mode; fx: Fx; cursor: [number, number]; mac: boolean };
type Shot = { w: number; h: number; url: string };

const INDEX = Number(new URLSearchParams(location.search).get("m") ?? 0);
const call = <T,>(action: string, args: Record<string, unknown> = {}) => api.tool<T>("mouse-helpers", action, { index: INDEX, ...args });
const close = () => void call("close").catch(() => {});

export function Overlay() {
  const [mon, setMon] = useState<Mon | null>(null);
  const [mode, setMode] = useState<Mode>({ kind: "none" });
  const [fx, setFx] = useState<Fx>({ rings: false, cross: false, spot: false, follow: false, accent: null, accent_mon: 0 });
  const [cur, setCur] = useState<{ x: number; y: number } | null>(null);
  const [mac, setMac] = useState(false);

  useEffect(() => {
    void call<Hello>("hello").then((h) => {
      setMon(h.mon);
      setMode(h.mode);
      setFx(h.fx);
      draws.current = h.fx.rings || h.fx.cross || h.fx.spot;
      at.current = h.cursor;
      setMac(h.mac);
      if (h.mon) setCur(toLocal(h.mon, h.cursor[0], h.cursor[1]));
    });
  }, []);
  // Where the pointer is, kept out of React's state while nothing drawn here
  // needs it: the ring that follows the pointer moves itself.
  const at = useRef<[number, number] | null>(null);
  const draws = useRef(false);
  const monRef = useRef(mon);
  monRef.current = mon;
  // The screen can change size while the click rings or crosshairs stay on.
  useEffect(() => on<Mon>("screen-kit:mon", (m) => setMon((old) => (old && old.x === m.x && old.y === m.y && old.w === m.w && old.h === m.h && old.unit === m.unit ? old : m))), []);
  useEffect(() => on<Mode>("screen-kit:mode", setMode), []);
  useEffect(
    () =>
      on<Fx>("screen-kit:fx", (f) => {
        draws.current = f.rings || f.cross || f.spot;
        setFx(f);
        if (monRef.current && at.current) setCur(toLocal(monRef.current, ...at.current));
      }),
    [],
  );
  useEffect(
    () =>
      on<[number, number]>("screen-kit:cursor", ([x, y]) => {
        at.current = [x, y];
        if (monRef.current && draws.current) setCur(toLocal(monRef.current, x, y));
      }),
    [],
  );

  if (!mon) return null;
  const w = mon.w / mon.unit;
  const h = mon.h / mon.unit;
  const inside = cur != null && cur.x >= 0 && cur.y >= 0 && cur.x < w && cur.y < h;
  return (
    <div className="ovl">
      {mode.kind === "ruler" && <Ruler mon={mon} mac={mac} />}
      {mode.kind === "zoom" && <Zoom mon={mon} />}
      {mode.kind === "jump" && <Jump mon={mon} />}
      {mode.kind === "text" && <TextBox mon={mon} />}
      {mode.kind === "crop" && <Crop mon={mon} mode={mode} />}
      {fx.spot && cur && <Spotlight x={cur.x} y={cur.y} on={inside} />}
      {fx.follow && <FollowRing mon={mon} at={at} />}
      {fx.cross && cur && <Crosshairs x={cur.x} y={cur.y} w={w} h={h} />}
      {fx.rings && <Rings mon={mon} cur={cur} />}
      {fx.accent && fx.accent_mon === INDEX && <AccentStrip list={fx.accent[0]} idx={fx.accent[1]} />}
    </div>
  );
}

// ------------------------------------------------------------ passive fx

function Spotlight({ x, y, on: here }: { x: number; y: number; on: boolean }) {
  // The hole shrinks onto the pointer, then the whole thing fades (Rust ends it).
  const [r, setR] = useState(900);
  useEffect(() => {
    const id = requestAnimationFrame(() => setR(70));
    return () => cancelAnimationFrame(id);
  }, []);
  return (
    <div
      className="ovl-spot"
      style={{ background: here ? `radial-gradient(circle at ${x}px ${y}px, transparent ${r}px, rgba(0,0,0,0.62) ${r + 2}px)` : "rgba(0,0,0,0.62)" }}
    >
      {here && <div className="ovl-spot-ring" style={{ left: x, top: y }} />}
    </div>
  );
}

/** The pulsing ring that stays on the pointer. It's drawn on a screen only
 * while part of it shows there, and moves without a new render each time. */
function FollowRing({ mon, at }: { mon: Mon; at: RefObject<[number, number] | null> }) {
  const el = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const place = ([x, y]: [number, number]) => {
      if (!el.current) return;
      const p = toLocal(mon, x, y);
      const shows = nearScreen(mon, p, 90);
      el.current.style.display = shows ? "" : "none";
      if (shows) el.current.style.transform = `translate(${p.x}px, ${p.y}px)`;
    };
    if (at.current) place(at.current);
    return on<[number, number]>("screen-kit:cursor", place);
  }, [mon, at]);
  return (
    <div ref={el} className="ovl-follow">
      <div className="ovl-spot-ring" />
    </div>
  );
}

function Crosshairs({ x, y, w, h }: { x: number; y: number; w: number; h: number }) {
  const gap = 12;
  const showV = x >= 0 && x < w;
  const showH = y >= 0 && y < h;
  return (
    <>
      {showH && <div className="ovl-cross h" style={{ top: y - 1, left: 0, width: Math.max(0, x - gap) }} />}
      {showH && <div className="ovl-cross h" style={{ top: y - 1, left: x + gap, right: 0 }} />}
      {showV && <div className="ovl-cross v" style={{ left: x - 1, top: 0, height: Math.max(0, y - gap) }} />}
      {showV && <div className="ovl-cross v" style={{ left: x - 1, top: y + gap, bottom: 0 }} />}
    </>
  );
}

type Ring = { id: number; x: number; y: number; right: boolean };

function Rings({ mon, cur }: { mon: Mon; cur: { x: number; y: number } | null }) {
  const [rings, setRings] = useState<Ring[]>([]);
  const [held, setHeld] = useState<null | "left" | "right">(null);
  const prev = useRef({ left: false, right: false });
  const timers = useRef(new Set<number>());
  useEffect(() => {
    const pending = timers.current;
    return () => {
      for (const id of pending) window.clearTimeout(id);
      pending.clear();
    };
  }, []);
  useEffect(
    () =>
      on<{ x: number; y: number; left: boolean; right: boolean }>("screen-kit:click", (c) => {
        const p = toLocal(mon, c.x, c.y);
        const add = (right: boolean) => {
          const id = Math.random();
          setRings((r) => [...r.slice(-12), { id, x: p.x, y: p.y, right }]);
          const timer = window.setTimeout(() => {
            timers.current.delete(timer);
            setRings((r) => r.filter((x) => x.id !== id));
          }, 700);
          timers.current.add(timer);
        };
        if (c.left && !prev.current.left) add(false);
        if (c.right && !prev.current.right) add(true);
        prev.current = { left: c.left, right: c.right };
        setHeld(c.left ? "left" : c.right ? "right" : null);
      }),
    [mon],
  );
  return (
    <>
      {held && cur && <div className={`ovl-held ${held}`} style={{ left: cur.x, top: cur.y }} />}
      {rings.map((r) => (
        <div key={r.id} className={`ovl-ring ${r.right ? "right" : ""}`} style={{ left: r.x, top: r.y }} />
      ))}
    </>
  );
}

function AccentStrip({ list, idx }: { list: string[]; idx: number }) {
  return (
    <div className="ovl-accent" role="listbox" aria-label="Accented letters">
      {list.map((c, i) => (
        <span key={c + i} className={i === idx ? "on" : ""} role="option" aria-selected={i === idx}>
          {c}
        </span>
      ))}
      <small>Space / → next · ← back · let go to type · Esc cancel</small>
    </div>
  );
}

// ------------------------------------------------------- interactive bits

/** Loads the frozen screenshot for this screen. */
function useShot() {
  const [shot, setShot] = useState<Shot | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    call<Shot>("shot").then(setShot, (e) => setErr(errText(e)));
  }, []);
  return { shot, err };
}

/** Escape closes; losing focus (alt-tab, a click elsewhere) closes too. */
function useExit(extra?: (e: KeyboardEvent) => void) {
  const ref = useRef(extra);
  ref.current = extra;
  useEffect(() => {
    let had = document.hasFocus();
    window.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      } else ref.current?.(e);
    };
    const focus = () => (had = true);
    const blur = () => {
      if (had) close();
    };
    window.addEventListener("keydown", key);
    window.addEventListener("focus", focus);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", blur);
    };
  }, []);
}

function Hint({ children }: { children: ReactNode }) {
  return <div className="ovl-hint">{children}</div>;
}

// ------------------------------------------------------------------ ruler

type RulerTool = "space" | "h" | "v" | "box";
const RULER_TOOLS: { id: RulerTool; label: string; key: string }[] = [
  { id: "space", label: "Gaps", key: "1" },
  { id: "h", label: "Across", key: "2" },
  { id: "v", label: "Down", key: "3" },
  { id: "box", label: "Box", key: "4" },
];

function Ruler({ mon, mac }: { mon: Mon; mac: boolean }) {
  const { shot, err } = useShot();
  const [tool, setTool] = useState<RulerTool>("space");
  const [tol, setTol] = useState(24);
  const [p, setP] = useState<{ x: number; y: number } | null>(null);
  const [box, setBox] = useState<{ a: { x: number; y: number }; b: { x: number; y: number }; done: boolean } | null>(null);
  const [copied, setCopied] = useState<{ text: string; ok: boolean } | null>(null);
  const copiedTimer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(copiedTimer.current), []);
  const data = useRef<ImageData | null>(null);
  const cw = mon.w / mon.unit;
  const ch = mon.h / mon.unit;
  // Image pixels per CSS px, and per displayed unit (px on Windows, points on a Mac).
  const k = shot ? shot.w / cw : 1;
  const perUnit = shot ? shot.w / mon.w : 1;

  useEffect(() => {
    if (!shot) return;
    const im = new Image();
    im.onload = () => {
      const c = document.createElement("canvas");
      c.width = shot.w;
      c.height = shot.h;
      const g = c.getContext("2d", { willReadFrequently: true });
      if (!g) return;
      g.drawImage(im, 0, 0);
      data.current = g.getImageData(0, 0, shot.w, shot.h);
    };
    im.src = shot.url;
  }, [shot]);

  const label = (n: number) => `${Math.round(n / perUnit)}`;
  const copy = (text: string) => {
    const say = (ok: boolean) => {
      setCopied({ text, ok });
      window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => setCopied(null), 1200);
    };
    void api.clipCopy(text).then(
      () => say(true),
      () => say(false),
    );
  };
  useExit((e) => {
    const t = RULER_TOOLS.find((x) => x.key === e.key);
    if (t) (setTool(t.id), setBox(null));
    if (e.key === "+" || e.key === "=") setTol((v) => Math.min(120, v + 6));
    if (e.key === "-") setTol((v) => Math.max(0, v - 6));
  });

  let edges = null as null | { l: number; r: number; t: number; b: number; wpx: number; hpx: number };
  if (p && data.current && shot && tool !== "box") {
    const e = findEdges(data.current.data, shot.w, shot.h, p.x * k, p.y * k, tol);
    edges = { l: e.left / k, r: (e.right + 1) / k, t: e.top / k, b: (e.bottom + 1) / k, wpx: e.right - e.left + 1, hpx: e.bottom - e.top + 1 };
  }
  const r = box ? rectOf(box.a, box.b) : null;
  const text = edges
    ? tool === "h"
      ? `${label(edges.wpx)}`
      : tool === "v"
        ? `${label(edges.hpx)}`
        : `${label(edges.wpx)} × ${label(edges.hpx)}`
    : r
      ? `${label(r.w * k)} × ${label(r.h * k)}`
      : "";

  return (
    <div
      className="ovl-live ovl-ruler"
      onMouseMove={(e) => {
        setP({ x: e.clientX, y: e.clientY });
        if (box && !box.done) setBox({ ...box, b: { x: e.clientX, y: e.clientY } });
      }}
      onMouseDown={(e) => {
        if (e.button === 2) return close();
        if (tool === "box") setBox({ a: { x: e.clientX, y: e.clientY }, b: { x: e.clientX, y: e.clientY }, done: false });
      }}
      onMouseUp={() => {
        // A finished box copies its size too; a click without a drag is no box.
        if (tool === "box") {
          if (!box || box.done) return;
          if (!r || r.w < 2 || r.h < 2) return setBox(null);
          setBox({ ...box, done: true });
        }
        if (text) copy(text);
      }}
      onWheel={(e) => setTol((v) => clamp(v + (e.deltaY < 0 ? 6 : -6), 0, 120))}
      onContextMenu={(e) => e.preventDefault()}
    >
      {shot && <img className="ovl-shot" src={shot.url} alt="" draggable={false} />}
      {err && <Hint>{err}</Hint>}
      {edges && p && (
        <>
          {tool !== "v" && <div className="ovl-measure h" style={{ left: edges.l, width: edges.r - edges.l, top: p.y }} />}
          {tool !== "h" && <div className="ovl-measure v" style={{ top: edges.t, height: edges.b - edges.t, left: p.x }} />}
        </>
      )}
      {r && <div className="ovl-box" style={{ left: r.x, top: r.y, width: r.w, height: r.h }} />}
      {p && text && (
        <div className="ovl-tag" style={besidePointer(p, 130, 28, cw, ch)}>
          {copied?.text === text ? (copied.ok ? "Copied" : "Couldn't copy") : `${text} ${mac ? "pt" : "px"}`}
        </div>
      )}
      <div className="ovl-bar" onMouseDown={(e) => e.stopPropagation()} onMouseUp={(e) => e.stopPropagation()}>
        {RULER_TOOLS.map((t) => (
          <button key={t.id} className={tool === t.id ? "on" : ""} onClick={() => (setTool(t.id), setBox(null))} title={`${t.label} (${t.key})`}>
            {t.label} <kbd>{t.key}</kbd>
          </button>
        ))}
        <span className="ovl-bar-note">{tool === "box" ? "Drag a box" : `Scroll to tune edges · ${tol}`}</span>
        <button onClick={close} title="Close (Esc)">
          Done
        </button>
      </div>
    </div>
  );
}

// ----------------------------------------------------------- zoom & draw

type Pt = { x: number; y: number };
type Mark = { kind: "pen" | "line" | "rect" | "arrow" | "text"; color: string; size: number; pts: Pt[]; text?: string };
type Shape = Exclude<Mark["kind"], "text">;
const SHAPES: { id: Shape; label: string; icon: LucideIcon; keys: string }[] = [
  { id: "pen", label: "Pen", icon: Pencil, keys: "drag" },
  { id: "line", label: "Line", icon: Minus, keys: "Shift and drag" },
  { id: "rect", label: "Box", icon: Square, keys: "Ctrl and drag" },
  { id: "arrow", label: "Arrow", icon: MoveUpRight, keys: "Ctrl, Shift and drag" },
];
const COLORS: Record<string, string> = { r: "#ff4d4d", g: "#38d66b", b: "#3d9bff", y: "#ffd23f", o: "#ffb23f", p: "#ff5fd2", w: "#ffffff", k: "#111111" };

function Zoom({ mon }: { mon: Mon }) {
  const { shot, err } = useShot();
  const canvas = useRef<HTMLCanvasElement>(null);
  const img = useRef<HTMLImageElement | null>(null);
  const [z, setZ] = useState(2);
  const [c, setC] = useState<Pt>({ x: 0, y: 0 });
  const [marks, setMarks] = useState<Mark[]>([]);
  const [draft, setDraft] = useState<Mark | null>(null);
  const [color, setColor] = useState("#ffb23f");
  const [size, setSize] = useState(4);
  const [typing, setTyping] = useState<Mark | null>(null);
  const [shape, setShape] = useState<Shape>("pen");
  // The bar hides (H) so it isn't in a recording.
  const [bar, setBar] = useState(true);
  const [flash, setFlash] = useState<string | null>(null);
  const frozen = useRef<Pt | null>(null);
  const flashTimer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(flashTimer.current), []);
  const cw = mon.w / mon.unit;
  const ch = mon.h / mon.unit;

  useEffect(() => {
    if (!shot) return;
    const im = new Image();
    im.onload = () => {
      img.current = im;
      setC((v) => ({ ...v }));
    };
    im.src = shot.url;
  }, [shot]);

  // View: image CSS-space origin for the current zoom and focus.
  const focus = frozen.current ?? c;
  const ox = viewOrigin(focus.x, z);
  const oy = viewOrigin(focus.y, z);
  const toImg = (p: Pt): Pt => ({ x: screenToImage(p.x, ox, z), y: screenToImage(p.y, oy, z) });

  const paint = useCallback(() => {
    const cv = canvas.current;
    const im = img.current;
    if (!cv || !im) return;
    const dpr = window.devicePixelRatio || 1;
    if (cv.width !== Math.round(cw * dpr)) {
      cv.width = Math.round(cw * dpr);
      cv.height = Math.round(ch * dpr);
    }
    const g = cv.getContext("2d");
    if (!g) return;
    g.setTransform(dpr * z, 0, 0, dpr * z, -ox * dpr * z, -oy * dpr * z);
    g.imageSmoothingEnabled = z < 3;
    g.drawImage(im, 0, 0, cw, ch);
    for (const m of [...marks, ...(draft ? [draft] : [])]) drawMark(g, m, false);
    if (typing) drawMark(g, typing, true);
  }, [cw, ch, z, ox, oy, marks, draft, typing]);
  useEffect(paint, [paint]);

  const startText = (at: Pt) => setTyping({ kind: "text", color, size: (size * 6) / z, pts: [toImg(at)], text: "" });
  const keys = (e: KeyboardEvent) => {
    if (typing) {
      if (e.key === "Enter") {
        if (typing.text) setMarks((m) => [...m, typing]);
        setTyping(null);
      } else if (e.key === "Backspace") setTyping({ ...typing, text: (typing.text ?? "").slice(0, -1) });
      // Shortcuts aren't text. AltGr is: Windows reports it as Ctrl + Alt.
      else if (e.key.length === 1 && (e.getModifierState("AltGraph") || !(e.ctrlKey || e.metaKey))) setTyping({ ...typing, text: (typing.text ?? "") + e.key });
      e.preventDefault();
      return;
    }
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && k === "z") setMarks((m) => m.slice(0, -1));
    else if ((e.ctrlKey || e.metaKey) && k === "c") void copyView();
    else if (COLORS[k] && !e.ctrlKey && !e.metaKey) setColor(COLORS[k]);
    else if (k === "e") setMarks([]);
    else if (k === "t") startText(c);
    else if (k === "arrowup" || k === "=" || k === "+") setZ((v) => clamp(v * 1.25, 1, 10));
    else if (k === "arrowdown" || k === "-") setZ((v) => clamp(v / 1.25, 1, 10));
    else if (k === "]") setSize((v) => clamp(v + 1, 1, 24));
    else if (k === "[") setSize((v) => clamp(v - 1, 1, 24));
    else if (k === "h" || k === "?") setBar((v) => !v);
  };
  useExit(keys);

  const copyView = async () => {
    const cv = canvas.current;
    if (!cv) return;
    try {
      if (IS_LINUX) await call("copy-picture", { png: cv.toDataURL("image/png").split(",")[1] });
      else {
        const blob = await new Promise<Blob | null>((res) => cv.toBlob(res, "image/png"));
        if (!blob) throw new Error("no image");
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      }
      setFlash("Copied to clipboard");
    } catch {
      setFlash("Couldn't copy the picture");
    }
    window.clearTimeout(flashTimer.current);
    flashTimer.current = window.setTimeout(() => setFlash(null), 1400);
  };

  return (
    <div
      className="ovl-live ovl-zoom"
      onMouseMove={(e) => {
        const p = { x: e.clientX, y: e.clientY };
        setC(p);
        if (draft) {
          const ip = toImg(p);
          setDraft(draft.kind === "pen" ? { ...draft, pts: [...draft.pts, ip] } : { ...draft, pts: [draft.pts[0], ip] });
        }
      }}
      onMouseDown={(e) => {
        if (e.button === 2) return close();
        if (typing) {
          if (typing.text) setMarks((m) => [...m, typing]);
          setTyping(null);
        }
        frozen.current = { x: e.clientX, y: e.clientY };
        const kind: Mark["kind"] = e.ctrlKey && e.shiftKey ? "arrow" : e.ctrlKey ? "rect" : e.shiftKey ? "line" : shape;
        const ip = toImg({ x: e.clientX, y: e.clientY });
        setDraft({ kind, color, size: size / z, pts: [ip, ip] });
      }}
      onMouseUp={() => {
        if (draft) setMarks((m) => [...m, draft]);
        setDraft(null);
        frozen.current = null;
      }}
      onWheel={(e) => setZ((v) => clamp(e.deltaY < 0 ? v * 1.15 : v / 1.15, 1, 10))}
      onContextMenu={(e) => e.preventDefault()}
    >
      <canvas ref={canvas} className="ovl-canvas" style={{ width: cw, height: ch, cursor: "crosshair" }} />
      {err && <Hint>{err}</Hint>}
      {flash && <Hint>{flash}</Hint>}
      {typing && !flash && <Hint>Type, then Enter. Click somewhere else to keep it too.</Hint>}
      {bar && (
        // Its clicks and wheel are its own: they must not draw or zoom.
        <div className="ovl-bar" onMouseDown={(e) => e.stopPropagation()} onMouseUp={(e) => e.stopPropagation()} onWheel={(e) => e.stopPropagation()}>
          {SHAPES.map((t) => (
            <button key={t.id} className={shape === t.id ? "on" : ""} aria-pressed={shape === t.id} aria-label={t.label} title={`${t.label} (${t.keys})`} onClick={() => setShape(t.id)}>
              <t.icon />
            </button>
          ))}
          <button aria-label="Type text" title="Type text in the middle (T types at the pointer)" className={typing ? "on" : ""} onClick={() => startText({ x: cw / 2, y: ch / 2 })}>
            <Type />
          </button>
          <i />
          {Object.entries(COLORS).map(([key, hex]) => (
            <button key={key} className={`ovl-dot ${color === hex ? "on" : ""}`} aria-label={`Colour ${key.toUpperCase()}`} aria-pressed={color === hex} title={`Key ${key.toUpperCase()}`} onClick={() => setColor(hex)}>
              <span style={{ background: hex }} />
            </button>
          ))}
          <i />
          <button aria-label="Undo" title={`Undo (${IS_MAC ? "⌘Z" : "Ctrl+Z"})`} disabled={!marks.length} onClick={() => setMarks((m) => m.slice(0, -1))}>
            <Undo2 />
          </button>
          <button aria-label="Clear the drawing" title="Clear (E)" disabled={!marks.length} onClick={() => setMarks([])}>
            <Eraser />
          </button>
          <button aria-label="Copy the picture" title={`Copy the picture (${IS_MAC ? "⌘C" : "Ctrl+C"})`} onClick={() => void copyView()}>
            <Copy />
          </button>
          <span className="ovl-bar-note" title="Scroll, or ↑ and ↓">
            {z.toFixed(1)}× · H hides this
          </span>
          <button onClick={close} title="Close (Esc)">
            Done
          </button>
        </div>
      )}
    </div>
  );
}

function drawMark(g: CanvasRenderingContext2D, m: Mark, caret: boolean) {
  g.strokeStyle = m.color;
  g.fillStyle = m.color;
  g.lineWidth = m.size;
  g.lineCap = "round";
  g.lineJoin = "round";
  const [a, b] = [m.pts[0], m.pts[m.pts.length - 1]];
  g.beginPath();
  if (m.kind === "pen") {
    g.moveTo(a.x, a.y);
    for (const p of m.pts) g.lineTo(p.x, p.y);
  } else if (m.kind === "line" || m.kind === "arrow") {
    g.moveTo(a.x, a.y);
    g.lineTo(b.x, b.y);
    if (m.kind === "arrow") {
      const ang = Math.atan2(b.y - a.y, b.x - a.x);
      const l = m.size * 5;
      g.moveTo(b.x, b.y);
      g.lineTo(b.x - l * Math.cos(ang - 0.45), b.y - l * Math.sin(ang - 0.45));
      g.moveTo(b.x, b.y);
      g.lineTo(b.x - l * Math.cos(ang + 0.45), b.y - l * Math.sin(ang + 0.45));
    }
  } else if (m.kind === "rect") {
    g.rect(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.abs(b.x - a.x), Math.abs(b.y - a.y));
  } else if (m.kind === "text") {
    g.font = `600 ${m.size}px "Segoe UI", system-ui, sans-serif`;
    g.fillText((m.text ?? "") + (caret ? "▏" : ""), a.x, a.y);
    return;
  }
  g.stroke();
}

// ----------------------------------------------------------- cursor jump

type JumpScreen = { x: number; y: number; w: number; h: number; img: string | null };

function Jump({ mon }: { mon: Mon }) {
  const [screens, setScreens] = useState<JumpScreen[]>([]);
  // Centre the map where the pointer was when it opened (the overlay's own
  // idea of the pointer is only kept up to date while an effect is on).
  const start = useRef<{ x: number; y: number } | null>(null);
  useEffect(() => {
    let live = true;
    call<{ screens: JumpScreen[]; at: [number, number] }>("jump-data")
      .then((d) => {
        if (!live) return;
        start.current = toLocal(mon, d.at[0], d.at[1]);
        setScreens(d.screens);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [mon]);
  useExit();
  const { shot } = useShot();
  if (!screens.length) return <div className="ovl-live" />;
  const minX = Math.min(...screens.map((s) => s.x));
  const minY = Math.min(...screens.map((s) => s.y));
  const spanW = Math.max(...screens.map((s) => s.x + s.w)) - minX;
  const spanH = Math.max(...screens.map((s) => s.y + s.h)) - minY;
  const scale = Math.min(560 / spanW, 320 / spanH);
  const W = spanW * scale;
  const H = spanH * scale;
  const cw = mon.w / mon.unit;
  const chh = mon.h / mon.unit;
  const at = start.current ?? { x: cw / 2, y: chh / 2 };
  const left = clamp(at.x - W / 2, 8, cw - W - 8);
  const top = clamp(at.y - H / 2, 8, chh - H - 8);
  return (
    <div className="ovl-live ovl-jump-bg" onMouseDown={(e) => e.target === e.currentTarget && close()} onContextMenu={(e) => e.preventDefault()}>
      {shot && <img className="ovl-shot ovl-behind" src={shot.url} alt="" draggable={false} />}
      <div
        className="ovl-jump"
        style={{ left, top, width: W, height: H }}
        // On release, not press: moving the pointer while the button is
        // still down would leave it where the release lands.
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          const gx = Math.round(minX + (e.clientX - r.left) / scale);
          const gy = Math.round(minY + (e.clientY - r.top) / scale);
          void call("jump-to", { x: gx, y: gy });
        }}
      >
        {screens.map((s, i) => (
          <div key={i} className="ovl-jump-screen" style={{ left: (s.x - minX) * scale, top: (s.y - minY) * scale, width: s.w * scale, height: s.h * scale }}>
            {s.img && <img src={s.img} alt="" draggable={false} />}
          </div>
        ))}
      </div>
      <Hint>Click where the pointer should go · Esc to cancel</Hint>
    </div>
  );
}

// -------------------------------------------------------------- text grab

function TextBox({ mon }: { mon: Mon }) {
  const { shot, err } = useShot();
  const [a, setA] = useState<Pt | null>(null);
  const [b, setB] = useState<Pt | null>(null);
  useExit();
  const r = a && b ? rectOf(a, b) : null;
  return (
    <div
      className="ovl-live ovl-crop"
      onMouseDown={(e) => {
        if (e.button === 2) return close();
        setA({ x: e.clientX, y: e.clientY });
        setB({ x: e.clientX, y: e.clientY });
      }}
      onMouseMove={(e) => a && setB({ x: e.clientX, y: e.clientY })}
      onMouseUp={() => {
        setA(null);
        setB(null);
        if (!r || !shot || r.w < 8 || r.h < 8) return;
        const k = (shot.w * mon.unit) / mon.w;
        call("text-make", { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }).catch(close);
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {shot && <img className="ovl-shot" src={shot.url} alt="" draggable={false} />}
      {r && <div className="ovl-box crop" style={{ left: r.x, top: r.y, width: r.w, height: r.h }} />}
      <Hint>{err ?? "Drag a box around the words to copy · Esc to cancel"}</Hint>
    </div>
  );
}

// ------------------------------------------------------------ window crop

function Crop({ mon, mode }: { mon: Mon; mode: Extract<Mode, { kind: "crop" }> }) {
  const { shot, err } = useShot();
  const win = { ...toLocal(mon, mode.x, mode.y), w: mode.w / mon.unit, h: mode.h / mon.unit };
  const [a, setA] = useState<Pt | null>(null);
  const [b, setB] = useState<Pt | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const keep = (p: Pt): Pt => ({ x: clamp(p.x, win.x, win.x + win.w), y: clamp(p.y, win.y, win.y + win.h) });
  useExit();
  const r = a && b ? rectOf(a, b) : null;
  return (
    <div
      className="ovl-live ovl-crop"
      onMouseDown={(e) => {
        if (e.button === 2) return close();
        const p = keep({ x: e.clientX, y: e.clientY });
        setA(p);
        setB(p);
      }}
      onMouseMove={(e) => a && setB(keep({ x: e.clientX, y: e.clientY }))}
      onMouseUp={() => {
        if (!r || r.w < 8 || r.h < 8) {
          setA(null);
          setB(null);
          return;
        }
        const g = toGlobal(mon, r.x, r.y);
        call("crop-make", { x: g.x, y: g.y, w: Math.round(r.w * mon.unit), h: Math.round(r.h * mon.unit), title: mode.title }).catch((e) => {
          setMsg(errText(e));
          setA(null);
          setB(null);
        });
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {shot && <img className="ovl-shot" src={shot.url} alt="" draggable={false} />}
      <div className="ovl-crop-win" style={{ left: win.x, top: win.y, width: win.w, height: win.h }} />
      {r && <div className="ovl-box crop" style={{ left: r.x, top: r.y, width: r.w, height: r.h }} />}
      {r && b && r.w > 8 && r.h > 8 && (
        <div className="ovl-tag" style={besidePointer(b, 110, 28, mon.w / mon.unit, mon.h / mon.unit)}>
          {Math.round(r.w * mon.unit)} × {Math.round(r.h * mon.unit)}
        </div>
      )}
      <Hint>{err ?? msg ?? `Drag over the part of “${mode.title || "this window"}” to keep in view · Esc to cancel`}</Hint>
    </div>
  );
}
