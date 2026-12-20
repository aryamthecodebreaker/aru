import { Monitor, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText } from "../../lib/api";
import { Range, Spinner } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Level = { value: number; max: number };
type Screen = { id: string; name: string; internal: boolean; brightness: Level | null; contrast: Level | null; volume: Level | null; input: number | null; inputs: number[] };

const CODES = { brightness: 0x10, contrast: 0x12, volume: 0x62, input: 0x60 } as const;

export function inputName(v: number): string {
  const m: Record<number, string> = { 1: "VGA", 2: "VGA 2", 3: "DVI", 4: "DVI 2", 0x0f: "DisplayPort", 0x10: "DisplayPort 2", 0x11: "HDMI", 0x12: "HDMI 2", 0x13: "HDMI 3", 0x1b: "USB-C", 0x19: "Thunderbolt", 0x1a: "Thunderbolt" };
  return m[v & 0xff] ?? `Input ${(v & 0xff).toString(16).toUpperCase().padStart(2, "0")}`;
}

function Slider({ screen, kind, flash }: { screen: Screen; kind: "brightness" | "contrast" | "volume"; flash: ToolCtx["flash"] }) {
  const lvl = screen[kind];
  const [v, setV] = useState(lvl?.value ?? 0);
  const timer = useRef(0);
  if (!lvl) return null;
  const send = (value: number) => {
    window.clearTimeout(timer.current);
    // DDC is slow: send at most every 150 ms while dragging.
    timer.current = window.setTimeout(
      () => void api.tool("monitor-controls", "set", { id: screen.id, code: CODES[kind], value: Math.round((value / 100) * lvl.max) }).catch((e) => flash(errText(e))),
      150,
    );
  };
  const pct = Math.round((v / lvl.max) * 100);
  return (
    <div className="mc-row">
      <span className="muted">{kind[0].toUpperCase() + kind.slice(1)}</span>
      <Range
        label={`${screen.name} ${kind}`}
        value={pct}
        onChange={(p) => {
          setV(Math.round((p / 100) * lvl.max));
          send(p);
        }}
      />
      <span className="num muted">{pct}%</span>
    </div>
  );
}

function MonitorControls({ flash }: ToolCtx) {
  const [screens, setScreens] = useState<Screen[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () => {
    setScreens(null);
    setErr(null);
    void api
      .tool<Screen[]>("monitor-controls", "list")
      .then(setScreens)
      .catch((e) => (setErr(errText(e)), setScreens([])));
  };
  useEffect(load, []);

  return (
    <div className="mc">
      <div className="row">
        <p className="muted grow">Change your monitors' own settings from here, the ones their buttons change.</p>
        <button className="btn ghost sm" onClick={load}>
          <RefreshCw /> Look again
        </button>
      </div>
      {screens === null && (
        <p className="muted">
          <Spinner /> Asking the monitors…
        </p>
      )}
      {err && <p className="err">{err}</p>}
      <div className="mc-list">
        {screens?.map((sc) => (
          <section key={sc.id} className="mc-screen">
            <h2 className="bay-h">{sc.name}</h2>
            <Slider screen={sc} kind="brightness" flash={flash} />
            <Slider screen={sc} kind="contrast" flash={flash} />
            <Slider screen={sc} kind="volume" flash={flash} />
            {sc.inputs.length > 1 && (
              <div className="mc-row">
                <span className="muted">Input</span>
                <div className="row">
                  {sc.inputs.map((i) => (
                    <button
                      key={i}
                      className={`btn sm ${sc.input === i ? "primary" : "ghost"}`}
                      onClick={() =>
                        void api
                          .tool("monitor-controls", "set", { id: sc.id, code: CODES.input, value: i })
                          .then(() => setScreens((all) => all?.map((x) => (x.id === sc.id ? { ...x, input: i } : x)) ?? null))
                          .catch((e) => flash(errText(e)))
                      }
                    >
                      {inputName(i)}
                    </button>
                  ))}
                </div>
              </div>
            )}
          </section>
        ))}
      </div>
      <p className="faint">External monitors need DDC/CI switched on in their own menu (most have it on). Switching input sends this monitor to the other computer or console.</p>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "monitor-controls",
  name: "Monitor controls",
  blurb: "Change external monitor brightness, contrast and input.",
  icon: Monitor,
  platforms: ["windows"],
  status: "ready",
  words: ["change monitor input", "power display", "brightness", "ddc", "contrast", "input source", "monitor"],
  Comp: MonitorControls,
};
