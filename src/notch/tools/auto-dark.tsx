import { Moon, Sun, SunMoon } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { useSettings } from "../../lib/hooks";
import { IS_MAC, OS_NAME } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Status = { dark: boolean; wanted: boolean; on: boolean };

function AutoDark(_: ToolCtx) {
  const { s, set } = useSettings();
  const on = s["tool.auto-dark.on"] === "1";
  const dark = s["tool.auto-dark.dark"] || "19:00";
  const light = s["tool.auto-dark.light"] || "07:00";
  const [st, setSt] = useState<Status | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    const load = () => void api.tool<Status>("auto-dark", "status").then(setSt).catch((e) => setErr(errText(e)));
    load();
    // The switch happens on a background tick; follow it.
    const t = window.setInterval(load, 5000);
    return () => window.clearInterval(t);
  }, [on, dark, light]);

  return (
    <div className="ctl">
      <div className="ctl-row">
        <SunMoon />
        <div className="grow">
          <h2 className="bay-h">Switch automatically</h2>
          <p className="faint">
            {on ? `Dark from ${dark}, light from ${light}.` : `${OS_NAME} stays as you set it.`}
            {st && ` It's ${st.dark ? "dark" : "light"} now.`}
          </p>
        </div>
        <Switch on={on} label="Switch automatically" onChange={(v) => void set("tool.auto-dark.on", v ? "1" : "0")} />
      </div>
      <div className="ctl-row">
        <Moon />
        <div className="grow">
          <h2 className="bay-h">Dark at</h2>
        </div>
        <input type="time" className="field" value={dark} onChange={(e) => e.target.value && void set("tool.auto-dark.dark", e.target.value)} aria-label="Dark at" />
      </div>
      <div className="ctl-row">
        <Sun />
        <div className="grow">
          <h2 className="bay-h">Light at</h2>
        </div>
        <input type="time" className="field" value={light} onChange={(e) => e.target.value && void set("tool.auto-dark.light", e.target.value)} aria-label="Light at" />
      </div>
      <p className="faint">
        Changing the theme yourself in between is fine: Aru only switches at these times.
        {IS_MAC && " The first switch asks to let Aru control System Events; allow it."}
      </p>
      {err && <p className="pasteas-err">{err}</p>}
    </div>
  );
}

export const tool: ToolDef = {
  id: "auto-dark",
  name: "Auto dark mode",
  blurb: "Switch between light and dark at the times you pick.",
  icon: SunMoon,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["schedule dark mode", "light switch", "theme schedule", "night mode", "dark mode schedule"],
  Comp: AutoDark,
};
