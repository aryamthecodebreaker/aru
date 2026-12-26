import { Moon, Sun, SunMoon } from "../../ui/icons";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { lightParts, nextSwitch } from "../../lib/daynight";
import { useNow, useSettings } from "../../lib/hooks";
import { IS_MAC, OS_NAME } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Status = { dark: boolean; wanted: boolean; on: boolean };

const inWords = (mins: number) => [mins >= 60 && `${Math.floor(mins / 60)} h`, mins % 60 && `${mins % 60} min`].filter(Boolean).join(" ");

/** Midnight to midnight, the light hours lit, with a line at the time now. */
function DayBar({ dark, light, now }: { dark: string; light: string; now: number }) {
  return (
    <div className="ad-bar" aria-hidden>
      {lightParts(dark, light).map((p) => (
        <i key={p.left} className="ad-light" style={{ left: `${p.left}%`, width: `${p.width}%` }} />
      ))}
      <i className="ad-now" style={{ left: `${(now / (24 * 60)) * 100}%` }} />
    </div>
  );
}

function AutoDark({ fail }: ToolCtx) {
  const { s, set } = useSettings();
  const on = s["tool.auto-dark.on"] === "1";
  const dark = s["tool.auto-dark.dark"] || "19:00";
  const light = s["tool.auto-dark.light"] || "07:00";
  const [st, setSt] = useState<Status | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const clock = new Date(useNow(15_000));
  const now = clock.getHours() * 60 + clock.getMinutes();
  useEffect(() => {
    const load = () =>
      void api
        .tool<Status>("auto-dark", "status")
        .then((x) => (setSt(x), setErr(null)))
        .catch((e) => setErr(errText(e)));
    load();
    // The switch happens on a background tick; follow it.
    const t = window.setInterval(load, 5000);
    return () => window.clearInterval(t);
  }, [on, dark, light]);

  const save = (key: string, value: string) => void set(`tool.auto-dark.${key}`, value).catch(fail);
  const next = nextSwitch(dark, light, now);
  const looks = st && (st.dark ? "dark" : "light");

  return (
    <div className="ctl">
      <label className="ctl-row">
        {st?.dark ? <Moon /> : <Sun />}
        <div className="grow">
          <h2 className="bay-h">Switch automatically</h2>
          <p className="faint">
            {!on
              ? `${OS_NAME} stays ${looks ?? "as you set it"} until you change it.`
              : next
                ? `${looks ? `It's ${looks} now. ` : ""}Turns ${next.to} in ${inWords(next.mins)}.`
                : "Both times are the same, so nothing switches. Change one of them."}
          </p>
        </div>
        <Switch on={on} label="Switch automatically" onChange={(v) => save("on", v ? "1" : "0")} />
      </label>
      <div className={`ctl-row ad-day ${on ? "" : "off"}`}>
        <div className="row">
          <label className="row">
            <Sun aria-hidden /> Light at
            <input type="time" className="field" value={light} onChange={(e) => e.target.value && save("light", e.target.value)} />
          </label>
          <span className="grow" />
          <label className="row">
            <Moon aria-hidden /> Dark at
            <input type="time" className="field" value={dark} onChange={(e) => e.target.value && save("dark", e.target.value)} />
          </label>
        </div>
        <DayBar dark={dark} light={light} now={now} />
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
  blurb: "Light by day, dark by night, on time.",
  icon: SunMoon,
  group: "Everyday",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  isOn: ({ s }) => s["tool.auto-dark.on"] === "1",
  words: ["schedule dark mode", "light switch", "theme schedule", "night mode", "dark mode schedule"],
  Comp: AutoDark,
};
