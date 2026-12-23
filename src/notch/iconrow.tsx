import { ChevronUp } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { PanelDef } from "./panels";

/** Long enough that crossing More on the way to an icon doesn't open it. */
const OPEN_MS = 90;
/** Forgives a pointer that cuts a corner on its way up to the second line. */
const CLOSE_MS = 220;
/** More pinned than this and the icons shrink to fit. */
const ROOMY = 18;

/** The row along the bottom of the board: the pinned panels, then More.
 *  Pointing at More lifts the other panels up as a second line, so any panel
 *  is still one click away. A tap, a click or the keyboard opens it too. */
export function IconRow({ row, rest, current, live, onPanel }: { row: PanelDef[]; rest: PanelDef[]; current: string | null; live: Set<string>; onPanel: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const timer = useRef(0);
  const more = useRef<HTMLButtonElement>(null);
  const pressedBy = useRef("");
  const after = (ms: number, to: boolean) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(to), ms);
  };
  const now = (to: boolean) => {
    window.clearTimeout(timer.current);
    setOpen(to);
  };
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const inRest = rest.some((x) => x.id === current);
  const button = (x: PanelDef, kind: "dock-btn" | "more-btn") => (
    <button
      key={x.id}
      className={`${kind} ${x.id === current ? "on" : ""}`}
      onClick={() => {
        now(false);
        // This button is about to go: don't leave the keyboard nowhere.
        if (kind === "more-btn") more.current?.focus();
        onPanel(x.id);
      }}
      aria-label={x.title}
      aria-current={x.id === current ? "page" : undefined}
      data-tip={kind === "dock-btn" ? x.title : undefined}
    >
      <x.icon />
      {kind === "more-btn" && <span>{x.title}</span>}
      {live.has(x.id) && <i className="dock-lamp" aria-hidden />}
    </button>
  );

  return (
    <nav
      className={`dock ${row.length > ROOMY ? "tight" : ""}`}
      aria-label="Panels"
      onPointerEnter={() => open && now(true)}
      onPointerLeave={(e) => e.pointerType === "mouse" && after(CLOSE_MS, false)}
      onBlur={(e) => e.relatedTarget && !e.currentTarget.contains(e.relatedTarget) && now(false)}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.preventDefault();
        now(false);
        more.current?.focus();
      }}
    >
      {row.map((x) => button(x, "dock-btn"))}
      {rest.length > 0 && (
        <>
          <button
            ref={more}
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
            {!open && rest.some((x) => live.has(x.id)) && <i className="dock-lamp" aria-hidden />}
          </button>
          {open && <div className="more-line">{rest.map((x) => button(x, "more-btn"))}</div>}
        </>
      )}
    </nav>
  );
}
