import { BookKey, Search } from "../../ui/icons";
import { Fragment, useEffect, useState } from "react";
import { api, on } from "../../lib/api";
import { useAsync, useJsonSetting, useSettings } from "../../lib/hooks";
import { IS_LINUX, IS_MAC, LINUX_CAN, OS } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import { prettyHotkey } from "../command";
import { openTool, type ToolCtx, type ToolDef } from "./types";
import { comboName, type Rule } from "./wk/keys";
import { appSheet, filterGroups, keycaps, linuxGroups, MAC, WINDOWS, type Group } from "./wk/sheet";

// "Hold Win" (Windows): the notch opens on this sheet; letting go closes it.
if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
  on<boolean>("shortcut-sheet:hold", (show) => {
    if (show) openTool.set("shortcut-sheet");
  });
}

/** "Ctrl + C / X" as keycaps: one per key, a slash between alternatives. */
function Caps({ keys }: { keys: string }) {
  return keycaps(keys).map((alts, i) => (
    <span key={i} className="ss-cap">
      {alts.map((k, j) => (
        <Fragment key={k}>
          {j > 0 && <span className="faint">/</span>}
          <kbd>{k}</kbd>
        </Fragment>
      ))}
    </span>
  ));
}

function ShortcutSheet({ fail }: ToolCtx) {
  const { s, set } = useSettings();
  const [rules] = useJsonSetting<Rule[]>("tool.key-remapper.rules", []);
  const [q, setQ] = useState("");
  const bar = useAsync(() => api.commandStatus(), []);
  const [app, setApp] = useState<string | null>(null);
  const [desktop, setDesktop] = useState("");
  const hold = s["tool.shortcut-sheet.hold"] === "1";

  useEffect(() => {
    void api
      .tool<{ app: string | null; desktop?: string }>("shortcut-sheet", "front_app")
      .then((r) => (setApp(r.app), setDesktop(r.desktop ?? "")))
      .catch(() => {});
  }, []);

  const mod = IS_MAC ? "⌃ + ⌥ + ⌘" : IS_LINUX ? "Ctrl + Alt + Super" : "Ctrl + Alt + Win";
  // On Linux both are off until you turn them on.
  const zoneKeys = IS_LINUX ? LINUX_CAN.place && s["tool.window-layouts.keys"] === "1" : s["tool.window-layouts.keys"] !== "0";
  const hopKeys = IS_LINUX ? LINUX_CAN.windows && s["tool.window-hopper.keys"] === "1" : !IS_MAC;
  const aru: Group = {
    title: "Aru",
    items: [
      ...(bar.data?.active ? [[prettyHotkey(bar.data.active).split("+").join(" + "), "Command bar"] as [string, string]] : []),
      ...(zoneKeys ? ([[`${mod} + 1…9`, "Snap to zone"], [`${mod} + ← / →`, "Next zone"]] as [string, string][]) : []),
      ...(hopKeys ? [["Alt + `", "Next window of this app"] as [string, string]] : []),
      ...(OS === "windows" ? [["Shift + drag a window", "Drop it in a zone"] as [string, string]] : []),
      ...rules.filter((r) => r.on).map((r) => [comboName(r.from, IS_MAC), `→ ${r.to.key === "Disabled" ? "off" : comboName(r.to, IS_MAC)}${r.app ? ` in ${r.app}` : ""}`] as [string, string]),
    ],
  };
  const here = appSheet(app, OS);
  const groups = filterGroups([...(here ? [{ title: `You're in: ${here.name}`, items: here.items }] : []), ...(IS_MAC ? MAC : IS_LINUX ? linuxGroups(desktop) : WINDOWS), ...(aru.items.length ? [aru] : [])], q);

  return (
    <div className="ss">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Find a shortcut" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a shortcut" autoFocus />
        </div>
        {OS === "windows" && (
          <label className="row">
            <Switch
              on={hold}
              onChange={(v) =>
                void set("tool.shortcut-sheet.hold", v ? "1" : "0")
                  .then(() => api.tool("shortcut-sheet", "apply"))
                  .catch(fail)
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
          <section key={g.title} className={`ss-group ${here && g === groups[0] && !q ? "here" : ""}`}>
            <h2 className="bay-h">{g.title}</h2>
            <dl>
              {g.items.map(([k, d]) => (
                <div key={k + d} className="ss-item">
                  <dt>
                    <Caps keys={k} />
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
  blurb: "Shortcuts for the app you're in.",
  icon: BookKey,
  group: "Keys",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["show hotkeys", "shortcut guide", "keyboard shortcuts", "hotkeys", "cheat sheet"],
  Comp: ShortcutSheet,
};
