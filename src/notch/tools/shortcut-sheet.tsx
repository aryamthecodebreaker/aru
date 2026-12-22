import { BookKey, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText, on } from "../../lib/api";
import { useJsonSetting, useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import { openTool, type ToolCtx, type ToolDef } from "./types";
import { comboName, type Rule } from "./wk/keys";
import { appSheet, filterGroups, MAC, WINDOWS, type Group } from "./wk/sheet";

// "Hold Win" (Windows): the notch opens on this sheet; letting go closes it.
if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
  on<boolean>("shortcut-sheet:hold", (show) => {
    if (show) openTool.set("shortcut-sheet");
  });
}

function ShortcutSheet({ flash }: ToolCtx) {
  const { s, set } = useSettings();
  const [rules] = useJsonSetting<Rule[]>("tool.key-remapper.rules", []);
  const [q, setQ] = useState("");
  const [app, setApp] = useState<string | null>(null);
  const hold = s["tool.shortcut-sheet.hold"] === "1";

  useEffect(() => {
    void api
      .tool<{ app: string | null }>("shortcut-sheet", "front_app")
      .then((r) => setApp(r.app))
      .catch(() => {});
  }, []);

  const mod = IS_MAC ? "Ctrl+Option+Cmd" : "Ctrl+Alt+Win";
  const aru: Group = {
    title: "Aru",
    items: [
      [IS_MAC ? "⌥ + Space" : "Win + Alt + Space", "Command bar (change it in Settings)"],
      [`${mod} + 1…9`, "Put the window in a layout zone"],
      [`${mod} + ← / →`, "Move the window along the zones"],
      ...(IS_MAC ? [] : ([["Alt + `", "Next window of this app"], ["Shift + drag a window", "Drop it in a zone"]] as [string, string][])),
      ...rules.filter((r) => r.on).map((r) => [comboName(r.from, IS_MAC), `→ ${r.to.key === "Disabled" ? "off" : comboName(r.to, IS_MAC)}${r.app ? ` in ${r.app}` : ""}`] as [string, string]),
    ],
  };
  const here = appSheet(app, IS_MAC);
  const groups = filterGroups([...(here ? [{ title: `${here.name} (${app})`, items: here.items }] : []), ...(IS_MAC ? MAC : WINDOWS), aru], q);

  return (
    <div className="ss">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Find a shortcut" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a shortcut" />
        </div>
        {!IS_MAC && (
          <label className="row">
            <Switch
              on={hold}
              onChange={(v) =>
                void set("tool.shortcut-sheet.hold", v ? "1" : "0")
                  .then(() => api.tool("shortcut-sheet", "apply"))
                  .catch((e) => flash(errText(e)))
              }
              label="Hold the Windows key to show this sheet"
            />
            <span className="muted">
              Hold <kbd>Win</kbd> to show
            </span>
          </label>
        )}
      </div>
      <div className="ss-groups">
        {groups.map((g) => (
          <section key={g.title} className="ss-group">
            <h2 className="bay-h">{g.title}</h2>
            <dl>
              {g.items.map(([k, d]) => (
                <div key={k + d} className="ss-item">
                  <dt>
                    <kbd>{k}</kbd>
                  </dt>
                  <dd>{d}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
        {groups.length === 0 && <p className="muted">No shortcut matches “{q}”.</p>}
      </div>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "shortcut-sheet",
  name: "Shortcut cheat sheet",
  blurb: IS_MAC ? "See the keyboard shortcuts for macOS and your apps." : "See the keyboard shortcuts for Windows and your apps.",
  icon: BookKey,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["show hotkeys", "shortcut guide", "keyboard shortcuts", "hotkeys", "cheat sheet"],
  Comp: ShortcutSheet,
};
