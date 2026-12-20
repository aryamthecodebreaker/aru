import { AppWindow, RefreshCw, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { fuzzyAny } from "../../lib/fuzzy";
import { useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Win = { id: string; app: string; title: string; minimized: boolean };

function WindowHopper({ flash }: ToolCtx) {
  const { s, set } = useSettings();
  const [wins, setWins] = useState<Win[]>([]);
  const [q, setQ] = useState("");
  const keys = s["tool.window-hopper.keys"] !== "0";
  const load = () =>
    void api
      .tool<Win[]>("window-hopper", "list")
      .then(setWins)
      .catch((e) => flash(errText(e)));
  useEffect(load, []);

  const text = q.trim();
  const shown = wins.filter((w) => !text || fuzzyAny(text, [w.app, w.title]) != null);
  const groups: [string, Win[]][] = [];
  for (const w of shown) {
    const g = groups.find(([a]) => a === w.app);
    if (g) g[1].push(w);
    else groups.push([w.app, [w]]);
  }

  return (
    <div className="wh">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input
            className="field"
            placeholder="Find a window"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && shown[0] && void api.tool("window-hopper", "focus", { id: shown[0].id }).catch((er) => flash(errText(er)))}
            aria-label="Find a window"
          />
        </div>
        <button className="icon-btn" aria-label="Refresh" onClick={load}>
          <RefreshCw />
        </button>
        {!IS_MAC && (
          <label className="row">
            <Switch
              on={keys}
              onChange={(v) =>
                void set("tool.window-hopper.keys", v ? "1" : "0")
                  .then(() => api.tool<boolean>("window-hopper", "apply"))
                  .then((ok) => v && !ok && flash("Alt+` is taken by another app"))
              }
              label="Alt+backtick cycles this app's windows"
            />
            <span className="muted">
              <kbd>Alt</kbd>+<kbd>`</kbd> cycles the app's windows
            </span>
          </label>
        )}
      </div>
      <div className="wh-groups">
        {groups.map(([app, list]) => (
          <section key={app} className="wh-group">
            <h2 className="bay-h">
              {app} <span className="faint">{list.length}</span>
            </h2>
            {list.map((w) => (
              <button key={w.id} className="wh-win" onClick={() => void api.tool("window-hopper", "focus", { id: w.id }).catch((e) => flash(errText(e)))}>
                <span className="wh-title">{w.title || "Untitled"}</span>
                {w.minimized && <span className="faint">minimised</span>}
              </button>
            ))}
          </section>
        ))}
        {groups.length === 0 && <p className="muted">{text ? `No window matches “${text}”.` : "No windows open."}</p>}
      </div>
      {IS_MAC && <p className="faint">macOS cycles an app's windows with ⌘+` already. Listing windows needs Accessibility access for Aru.</p>}
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "window-hopper",
  name: "Window hopper",
  blurb: "Cycle through the windows of the app you're in.",
  icon: AppWindow,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["cycle app windows", "switch windows", "same app windows", "window walker", "alt tab"],
  Comp: WindowHopper,
};
