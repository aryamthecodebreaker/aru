import { AppWindow, Search } from "../../ui/icons";
import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { fuzzyAny } from "../../lib/fuzzy";
import { useSettings } from "../../lib/hooks";
import { IS_LINUX, IS_MAC } from "../../lib/platform";
import { Spinner, Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";
import { appName } from "./wk/apps";

type Win = { id: string; app: string; title: string; minimized: boolean };

function WindowHopper({ flash, fail }: ToolCtx) {
  const { s, set } = useSettings();
  const [wins, setWins] = useState<Win[] | null>(null);
  const [q, setQ] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const keys = IS_LINUX ? s["tool.window-hopper.keys"] === "1" : s["tool.window-hopper.keys"] !== "0";
  const onFail = useRef(fail);
  onFail.current = fail;
  useEffect(() => {
    const load = () => api.tool<Win[]>("window-hopper", "list").then(setWins);
    load().catch((e) => (setWins([]), onFail.current(e)));
    // Windows open and close while the board is up.
    const t = window.setInterval(() => void load().catch(() => {}), 3000);
    return () => window.clearInterval(t);
  }, []);

  const text = q.trim();
  const shown = (wins ?? []).filter((w) => !text || fuzzyAny(text, [w.app, appName(w.app), w.title]) != null);
  const groups: [string, Win[]][] = [];
  for (const w of shown) {
    const g = groups.find(([a]) => a === w.app);
    if (g) g[1].push(w);
    else groups.push([w.app, [w]]);
  }
  const order = groups.flatMap(([, list]) => list);
  const sel = order.find((w) => w.id === picked) ?? order[0];
  const focus = (w: Win) => void api.tool("window-hopper", "focus", { id: w.id }).catch(fail);
  const move = (by: number) => {
    const to = order[order.indexOf(sel) + by];
    if (!to) return;
    setPicked(to.id);
    root.current?.querySelector(`[data-win="${CSS.escape(to.id)}"]`)?.scrollIntoView({ block: "nearest" });
  };

  return (
    <div className="wh" ref={root}>
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input
            className="field"
            placeholder="Find a window, then Enter"
            value={q}
            onChange={(e) => (setQ(e.target.value), setPicked(null))}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter" && sel) focus(sel);
              else if (e.key === "ArrowDown") (e.preventDefault(), move(1));
              else if (e.key === "ArrowUp") (e.preventDefault(), move(-1));
            }}
            aria-label="Find a window"
            autoFocus
          />
        </div>
        {!IS_MAC && (
          <label className="row">
            <Switch
              on={keys}
              onChange={(v) =>
                void set("tool.window-hopper.keys", v ? "1" : "0")
                  .then(() => api.tool<boolean>("window-hopper", "apply"))
                  .then((ok) => v && !ok && flash("Alt+` is taken by another app"))
                  .catch(fail)
              }
              label="Alt+backtick cycles this app's windows"
            />
            <span className="muted">
              <kbd>Alt</kbd> + <kbd>`</kbd> cycles the app's windows
            </span>
          </label>
        )}
      </div>
      {!wins && <Spinner />}
      <div className="wh-groups">
        {groups.map(([app, list]) => (
          <section key={app} className="wh-group">
            <h2 className="bay-h">
              {appName(app)} <span className="faint">{list.length}</span>
            </h2>
            {list.map((w) => (
              <button key={w.id} data-win={w.id} className={`wh-win ${w === sel ? "sel" : ""}`} onClick={() => focus(w)} title={w.title}>
                <span className="wh-title">{w.title || "Untitled"}</span>
                {w.minimized && <span className="faint">minimised</span>}
              </button>
            ))}
          </section>
        ))}
        {wins && groups.length === 0 && <p className="muted">{text ? `No window matches “${text}”.` : "No windows open."}</p>}
      </div>
      {IS_MAC && <p className="faint">macOS cycles an app's windows with ⌘ + ` already. Listing windows needs Accessibility access for Aru.</p>}
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "window-hopper",
  name: "Window hopper",
  blurb: "Jump to any open window of any app.",
  icon: AppWindow,
  group: "Windows",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "windows",
  status: "ready",
  words: ["cycle app windows", "switch windows", "same app windows", "window walker", "alt tab"],
  Comp: WindowHopper,
};
