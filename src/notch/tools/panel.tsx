import { ArrowLeft, Search } from "../../ui/icons";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { toolScore } from "./search";
import { Notice, Seg } from "../../ui/controls";
import { api, errText } from "../../lib/api";
import { useFeatures } from "../../lib/features";
import { useAsync, useSettings } from "../../lib/hooks";
import { createStore } from "../../lib/store";
import type { PanelProps } from "../panels";
import { nextTile } from "./grid-nav";
import { TOOLS, toolById } from "./index";
import { GROUPS, listedHere, onNotch, onlyOn, openTool, runsHere, type ToolCtx, type ToolDef, type ToolGroup } from "./types";

type Shown = "All" | ToolGroup;
/** The group picked last, kept while Aru runs. */
const shownGroup = createStore<Shown>("All");

const usable = (t: ToolDef) => t.status === "ready" && runsHere(t);
const isTextBox = (el: EventTarget) => el instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName);

/** Every tool in one grid. A tool opens its own screen here, runs, or jumps to its panel. */
export function ToolsPanel(props: PanelProps) {
  const open = toolById(openTool.use() ?? undefined);
  const [q, setQ] = useState("");
  const show = shownGroup.use();
  const [msg, setMsg] = useState<{ title: string; body?: string; err?: boolean } | null>(null);
  const here = useRef(false);
  useEffect(() => {
    here.current = true;
    return () => void (here.current = false);
  }, []);
  const ctx: ToolCtx = {
    ...props,
    flash: (title, body) => (here.current ? setMsg({ title, body }) : onNotch.say?.(title, body)),
    fail: (e) => (here.current ? setMsg({ title: errText(e), err: true }) : onNotch.say?.(errText(e))),
  };
  // Good news leaves by itself; errors stay until the next action.
  useEffect(() => {
    if (!msg || msg.err) return;
    const t = window.setTimeout(() => setMsg(null), 5000);
    return () => window.clearTimeout(t);
  }, [msg]);

  const search = useRef<HTMLInputElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const screen = useRef<HTMLDivElement>(null);
  const back = useRef<{ id: string; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!grid.current) return;
    const last = back.current;
    grid.current.scrollTop = last?.top ?? 0;
    if (last) grid.current.querySelector<HTMLButtonElement>(`[data-tool="${last.id}"]`)?.focus({ preventScroll: true });
    back.current = null;
  }, [open, q, show]);

  // The tile that had the focus is gone: without this, Esc goes nowhere
  // until something is clicked.
  useEffect(() => {
    if (open && !screen.current?.contains(document.activeElement)) screen.current?.focus({ preventScroll: true });
  }, [open]);

  // Before the early return below: hooks must run on every render.
  const features = useFeatures();
  const { s } = useSettings();
  const awake = useAsync(() => api.awakeGet(), [open]);
  const bar = useAsync(() => api.commandStatus(), []);

  const notice = msg && <Notice info={!msg.err}>{msg.body ? `${msg.title}. ${msg.body}` : msg.title}</Notice>;

  if (open?.Comp && usable(open)) {
    const Comp = open.Comp;
    const leave = () => {
      setMsg(null);
      openTool.set(null);
    };
    return (
      // Keyed so the tool view is a fresh element: otherwise it inherits the
      // grid's scroll position and opens part-way down.
      <div
        className="tool-screen"
        key={`tool-${open.id}`}
        ref={screen}
        tabIndex={-1}
        // Esc leaves a text box first, then the tool.
        onKeyDown={(e) => {
          if (e.key !== "Escape" || e.defaultPrevented || e.nativeEvent.isComposing) return;
          e.preventDefault();
          if (isTextBox(e.target)) screen.current?.focus();
          else leave();
        }}
      >
        <div className="row tool-screen-head">
          <button className="btn ghost sm" onClick={leave} title="Back to all tools (Esc)">
            <ArrowLeft /> All tools
          </button>
          <open.icon aria-hidden />
          <h2 className="bay-h">{open.name}</h2>
          <span className="faint truncate grow tool-screen-blurb">{open.blurb}</span>
        </div>
        {notice}
        <div className="tool-screen-body">
          <Comp {...ctx} />
        </div>
      </div>
    );
  }

  const start = (t: ToolDef) => {
    setMsg(null);
    if (!usable(t)) return;
    if (t.Comp) {
      back.current = { id: t.id, top: grid.current?.scrollTop ?? 0 };
      openTool.set(t.id);
    } else if (t.panel) props.go(t.panel);
    else if (t.run) void Promise.resolve(t.run(ctx)).catch(ctx.fail);
  };
  const text = q.trim();
  const listed = TOOLS.filter((t) => listedHere(t) && features.toolOn(t.id));
  const found = listed
    .map((tool) => ({ tool, score: toolScore(text, tool, true) ?? -1 }))
    .filter((match) => match.score >= 0)
    .sort((a, b) => b.score - a.score)
    .map((match) => match.tool);
  // Searching looks everywhere, best match first; otherwise tools sit in
  // their groups, the ones this computer can't run at the end of each.
  const sections: { title: string | null; tools: ToolDef[] }[] = text
    ? [{ title: null, tools: found }]
    : GROUPS.filter((g) => show === "All" || show === g)
        .map((g) => {
          const tools = listed.filter((t) => t.group === g);
          return { title: show === "All" ? g : null, tools: [...tools.filter(usable), ...tools.filter((t) => !usable(t))] };
        })
        .filter((x) => x.tools.length > 0);
  const state = { s, awake: (awake.data ?? 0) !== 0, barKey: bar.data?.active ?? null };

  const arrows = (e: KeyboardEvent) => {
    if (!grid.current || !(e.target instanceof HTMLElement)) return;
    const tiles = [...grid.current.querySelectorAll<HTMLButtonElement>(".tool-tile:enabled")];
    const from = tiles.indexOf(e.target as HTMLButtonElement);
    if (from < 0) return;
    const to = nextTile(tiles.map((t) => ({ x: t.offsetLeft, y: t.offsetTop })), from, e.key);
    if (to == null) return;
    e.preventDefault();
    if (to < 0) search.current?.focus();
    else tiles[to].focus();
  };

  return (
    <div className="tools" key="grid">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input ref={search} className="field" placeholder="Find a tool" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a tool"
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Escape" && q) {
                e.preventDefault();
                setQ("");
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                grid.current?.querySelector<HTMLButtonElement>("button:enabled")?.focus();
              } else if (e.key === "Enter" && text) {
                const first = found.find(usable);
                if (first) start(first);
              }
            }}
          />
        </div>
        <Seg label="Show" value={text ? "All" : show} onChange={(g) => (setQ(""), shownGroup.set(g))} options={(["All", ...GROUPS.filter((g) => TOOLS.some((t) => t.group === g && listedHere(t)))] as Shown[]).map((g) => ({ value: g, label: g }))} />
      </div>
      {notice}
      <div className="tools-grid" ref={grid} onKeyDown={arrows}>
        {sections.map(({ title, tools }) => (
          <section key={title ?? "all"} aria-label={title ?? "Tools"}>
            {title && <h2 className="bay-h">{title}</h2>}
            <div className="tools-row">
              {tools.map((t) => {
                const off = !usable(t);
                const tag = t.status !== "ready" ? "Coming soon" : off ? onlyOn(t) : t.shortcut?.(state);
                return (
                  <button key={t.id} data-tool={t.id} className={`tool-tile ${off ? "off" : ""}`} onClick={() => start(t)} disabled={off}>
                    <t.icon aria-hidden />
                    <span className="tool-name">
                      {t.name}
                      {!off && t.mark?.(state)}
                      {!off && t.isOn?.(state) && <span className="tool-on">On</span>}
                    </span>
                    <span className="tool-blurb faint">{t.blurb}</span>
                    {tag && <span className="tool-chip">{tag}</span>}
                  </button>
                );
              })}
            </div>
          </section>
        ))}
        {text && found.length === 0 && <p className="muted" role="status">No tool matches “{text}”. Try what you want to do, like “rename” or “colour”.</p>}
      </div>
    </div>
  );
}
