import { ArrowLeft, Search } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { toolScore } from "./search";
import { Notice, Seg } from "../../ui/controls";
import { useFeatures } from "../../lib/features";
import type { PanelProps } from "../panels";
import { TOOLS, toolById } from "./index";
import { listedHere, onlyOn, openTool, runsHere, type ToolCtx, type ToolDef } from "./types";

/** Every tool in one grid. A tool opens its own screen here, runs, or jumps to its panel. */
export function ToolsPanel(props: PanelProps) {
  const open = toolById(openTool.use() ?? undefined);
  const [q, setQ] = useState("");
  const [show, setShow] = useState<"all" | "ready">("all");
  const [msg, setMsg] = useState<{ title: string; body?: string; err?: boolean } | null>(null);
  const ctx: ToolCtx = { ...props, flash: (title, body) => setMsg({ title, body }) };

  const grid = useRef<HTMLDivElement>(null);
  const back = useRef<{ id: string; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!grid.current) return;
    const last = back.current;
    grid.current.scrollTop = last?.top ?? 0;
    if (last) grid.current.querySelector<HTMLButtonElement>(`[data-tool="${last.id}"]`)?.focus({ preventScroll: true });
    back.current = null;
  }, [open, q, show]);

  // Before the early return below: hooks must run on every render.
  const features = useFeatures();

  if (open?.Comp && open.status === "ready" && runsHere(open)) {
    const Comp = open.Comp;
    return (
      // Keyed so the tool view is a fresh element: otherwise it inherits the
      // grid's scroll position and opens part-way down.
      <div className="tool-screen" key={`tool-${open.id}`}>
        <div className="row tool-screen-head">
          <button className="btn ghost sm" onClick={() => { setMsg(null); openTool.set(null); }}>
            <ArrowLeft /> All tools
          </button>
          <open.icon aria-hidden />
          <h2 className="bay-h grow">{open.name}</h2>
          {onlyOn(open) && <span className="tool-chip">{onlyOn(open)}</span>}
        </div>
        {msg && <Notice info={!msg.err}>{msg.body ? `${msg.title}. ${msg.body}` : msg.title}</Notice>}
        <div className="tool-screen-body">
          <Comp {...ctx} />
        </div>
      </div>
    );
  }

  const start = (t: ToolDef) => {
    setMsg(null);
    if (t.status !== "ready" || !runsHere(t)) return;
    if (t.Comp) {
      back.current = { id: t.id, top: grid.current?.scrollTop ?? 0 };
      openTool.set(t.id);
    }
    else if (t.panel) props.go(t.panel);
    else if (t.run) void Promise.resolve(t.run(ctx)).catch((e) => setMsg({ title: String(e), err: true }));
  };
  const text = q.trim();
  const shown = TOOLS.filter((t) => listedHere(t) && features.toolOn(t.id));
  const list = shown
    .filter((t) => show === "all" || (t.status === "ready" && runsHere(t)))
    .map((t) => ({ tool: t, score: toolScore(text, t, true) ?? -1 }))
    .filter((match) => match.score >= 0)
    .sort((a, b) => b.score - a.score)
    .map((match) => match.tool);
  const ready = shown.filter((t) => t.status === "ready" && runsHere(t)).length;

  return (
    <div className="tools" key="grid">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Find a tool" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a tool"
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Escape" && q) {
                e.preventDefault();
                setQ("");
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                grid.current?.querySelector<HTMLButtonElement>("button:enabled")?.focus();
              }
            }}
          />
        </div>
        <Seg label="Show" value={show} onChange={setShow} options={[{ value: "all", label: `All ${shown.length}` }, { value: "ready", label: `Ready ${ready}` }]} />
      </div>
      {msg && <Notice info={!msg.err}>{msg.body ? `${msg.title}. ${msg.body}` : msg.title}</Notice>}
      <div className="tools-grid" ref={grid}>
        {list.map((t) => {
          const here = runsHere(t);
          const off = t.status !== "ready" || !here;
          const tag = t.status !== "ready" ? "Coming soon" : !here ? onlyOn(t) : null;
          return (
            <button key={t.id} data-tool={t.id} className={`tool-tile ${off ? "off" : ""}`} onClick={() => start(t)} disabled={off} title={t.blurb}>
              <t.icon aria-hidden />
              <span className="tool-name">{t.name}</span>
              <span className="tool-blurb faint">{t.blurb}</span>
              {tag && <span className="tool-chip">{tag}</span>}
            </button>
          );
        })}
      </div>
      {list.length === 0 && <p className="muted" role="status">No tool matches “{text}”.</p>}
    </div>
  );
}
