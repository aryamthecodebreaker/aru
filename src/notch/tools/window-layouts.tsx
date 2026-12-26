import { plural } from "../../lib/format";
import { LayoutDashboard } from "../../ui/icons";
import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import { useSettings } from "../../lib/hooks";
import { IS_LINUX, IS_MAC, OS } from "../../lib/platform";
import { Range, Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";
import { DEFAULT_LAYOUT, grid, gridOf, MAX_GRID, PRESETS, presetOf, zoneStyle, type Zone } from "./wk/layouts";

const K = "tool.window-layouts.";
const MOD = IS_MAC ? "Ctrl+Option+Cmd" : IS_LINUX ? "Ctrl+Alt+Super" : "Ctrl+Alt+Win";

function Mini({ zones, active, onPick, label }: { zones: Zone[]; active?: boolean; onPick: () => void; label: string }) {
  return (
    <button className={`wl-mini ${active ? "on" : ""}`} onClick={onPick} aria-pressed={active} title={label}>
      <span className="wl-mini-screen" aria-hidden>
        {zones.map((z, i) => (
          <span key={i} className="wl-zone" style={zoneStyle(z, 1.5)} />
        ))}
      </span>
      <span className="wl-mini-name">{label}</span>
    </button>
  );
}

function WindowLayouts({ flash, fail }: ToolCtx) {
  const { s, set } = useSettings();
  let zones: Zone[] = DEFAULT_LAYOUT.zones;
  try {
    const saved = JSON.parse(s[`${K}zones`] || "null") as Zone[] | null;
    if (Array.isArray(saved) && saved.length) zones = saved;
  } catch {
    /* default */
  }
  const gap = Number(s[`${K}gap`] ?? 8);
  const drag = s[`${K}drag`] !== "0";
  const keys = IS_LINUX ? s[`${K}keys`] === "1" : s[`${K}keys`] !== "0";
  const preset = presetOf(zones);
  const own = gridOf(zones);
  const [aspect, setAspect] = useState(16 / 9);

  useEffect(() => {
    void api
      .tool<{ w: number; h: number }[]>("window-layouts", "screens")
      .then((sc) => sc[0] && setAspect(sc[0].w / Math.max(1, sc[0].h)))
      .catch(() => {});
  }, []);

  const save = async (key: string, value: string) => {
    try {
      await set(K + key, value);
      await api.tool("window-layouts", "apply");
    } catch (e) {
      fail(e);
    }
  };
  const useZones = (z: Zone[]) => void save("zones", JSON.stringify(z));
  const snap = (i: number) =>
    void api
      .tool<{ app: string }>("window-layouts", "snap", { index: i })
      .then((r) => flash(`Moved ${r.app}`, `into zone ${i + 1}`))
      .catch(fail);
  const fill = () =>
    void api
      .tool<{ placed: number }>("window-layouts", "fill")
      .then((r) => flash(`Arranged ${plural(r.placed, "window")}`))
      .catch(fail);

  return (
    <div className="wl">
      <div className="wl-presets">
        {PRESETS.map((p) => (
          <Mini key={p.id} zones={p.zones} label={p.name} active={preset?.id === p.id} onPick={() => useZones(p.zones)} />
        ))}
        <div className={`wl-mini wl-custom ${own && !preset ? "on" : ""}`}>
          <span className="wl-mini-name">Your own grid</span>
          <div className="row">
            {(["Columns", "Rows"] as const).map((label, side) => (
              <div key={label} className="row" role="group" aria-label={label}>
                <span className="faint">{label}</span>
                <span className="seg">
                  {Array.from({ length: MAX_GRID[side] }, (_, i) => i + 1).map((n) => (
                    <button key={n} aria-label={`${n} ${label.toLowerCase()}`} aria-pressed={own?.[side] === n} onClick={() => useZones(side === 0 ? grid(n, own?.[1] ?? 1) : grid(own?.[0] ?? 1, n))}>
                      {n}
                    </button>
                  ))}
                </span>
              </div>
            ))}
          </div>
        </div>
      </div>
      <div className="wl-main">
        <div className="wl-screen" style={{ aspectRatio: String(aspect) }}>
          {zones.map((z, i) => (
            <button key={i} className="wl-zone big" style={zoneStyle(z, Math.min(6, gap / 2 + 1))} onClick={() => snap(i)} title={`Put the last window you used into zone ${i + 1}`}>
              {i + 1}
            </button>
          ))}
        </div>
        <p className="faint row">
          <span className="grow">Click a zone to move your last window there.</span>
          <button className="btn sm" onClick={fill} title="Put the open windows on this screen into the zones, front window first">
            Fill with open windows
          </button>
        </p>
        <div className="wl-settings">
          {OS === "windows" && (
            <label className="row">
              <Switch on={drag} onChange={(v) => void save("drag", v ? "1" : "0")} label="Hold Shift while dragging to snap" />
              <span>
                Hold <kbd>Shift</kbd> while dragging a window to drop it in a zone
              </span>
            </label>
          )}
          <label className="row">
            <Switch on={keys} onChange={(v) => void save("keys", v ? "1" : "0")} label="Zone shortcuts" />
            <span>
              <kbd>{MOD}</kbd> + <kbd>1</kbd>–<kbd>9</kbd> for a zone, <kbd>←</kbd> <kbd>→</kbd> to move along
            </span>
          </label>
          <div className="row">
            <span className="muted">Space between windows</span>
            <Range
              label="Space between windows"
              min={0}
              max={24}
              value={gap}
              onChange={(v) => void set(`${K}gap`, String(v)).catch(fail)}
              onCommit={() => void api.tool("window-layouts", "apply").catch(fail)}
            />
            <span className="num muted">{gap} px</span>
          </div>
          {IS_MAC && <p className="faint">Moving windows needs Aru allowed under System Settings › Privacy & Security › Accessibility.</p>}
        </div>
      </div>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "window-layouts",
  name: "Window layouts",
  blurb: "Snap windows into layouts you design.",
  icon: LayoutDashboard,
  group: "Windows",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "place",
  status: "ready",
  words: ["arrange windows", "fancyzones", "snap", "zones", "tile windows", "rectangle", "split screen"],
  Comp: WindowLayouts,
};
