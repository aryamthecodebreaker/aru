import { Monitor, RefreshCw } from "../../ui/icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errText } from "../../lib/api";
import { throttle } from "../../lib/throttle";
import { Range, Seg, Spinner } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Level = { value: number; max: number };
type Screen = { id: string; name: string; internal: boolean; brightness: Level | null; contrast: Level | null; volume: Level | null; input: number | null; inputs: number[] };

const CODES = { brightness: 0x10, contrast: 0x12, volume: 0x62, input: 0x60 } as const;

export function inputName(v: number): string {
  const m: Record<number, string> = { 1: "VGA", 2: "VGA 2", 3: "DVI", 4: "DVI 2", 0x0f: "DisplayPort", 0x10: "DisplayPort 2", 0x11: "HDMI", 0x12: "HDMI 2", 0x13: "HDMI 3", 0x1b: "USB-C", 0x19: "Thunderbolt", 0x1a: "Thunderbolt" };
  return m[v & 0xff] ?? `Input ${(v & 0xff).toString(16).toUpperCase().padStart(2, "0")}`;
}

function Slider({ screen, kind, fail }: { screen: Screen; kind: "brightness" | "contrast" | "volume"; fail: ToolCtx["fail"] }) {
  const lvl = screen[kind];
  const [v, setV] = useState(lvl?.value ?? 0);
  const latestFail = useRef(fail);
  latestFail.current = fail;
  // The screen follows the slider, but DDC is slow: at most every 150 ms.
  const send = useMemo(
    () => throttle(150, (value: number) => void api.tool("monitor-controls", "set", { id: screen.id, code: CODES[kind], value }).catch((e) => latestFail.current(e))),
    [screen.id, kind],
  );
  // "Look again" may find the monitor's own buttons moved it.
  useEffect(() => setV(lvl?.value ?? 0), [lvl?.value]);
  // Some monitors report a control with no range: there's nothing to slide.
  if (!lvl || lvl.max <= 0) return null;
  const pct = Math.round((v / lvl.max) * 100);
  return (
    <div className="mc-row">
      <span className="muted">{kind[0].toUpperCase() + kind.slice(1)}</span>
      <Range
        label={`${screen.name} ${kind}`}
        value={pct}
        onChange={(p) => {
          const value = Math.round((p / 100) * lvl.max);
          setV(value);
          send(value);
        }}
      />
      <span className="num muted">{pct}%</span>
    </div>
  );
}

function MonitorControls({ fail }: ToolCtx) {
  const [screens, setScreens] = useState<Screen[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // An input waiting for a second click: it can leave this screen dark.
  const [ask, setAsk] = useState<{ id: string; input: number } | null>(null);
  const load = () => {
    setBusy(true);
    setErr(null);
    void api
      .tool<Screen[]>("monitor-controls", "list")
      .then(setScreens)
      .catch((e) => (setErr(errText(e)), setScreens((all) => all ?? [])))
      .finally(() => setBusy(false));
  };
  useEffect(load, []);

  const switchTo = (sc: Screen, input: number) => {
    setAsk(null);
    void api
      .tool("monitor-controls", "set", { id: sc.id, code: CODES.input, value: input })
      .then(() => setScreens((all) => all?.map((x) => (x.id === sc.id ? { ...x, input } : x)) ?? null))
      .catch(fail);
  };

  return (
    <div className="mc">
      <div className="row">
        <p className="muted grow">Change your monitors' own settings from here, the ones their buttons change.</p>
        <button className="btn ghost sm" onClick={load} disabled={busy}>
          {busy ? <Spinner size={14} /> : <RefreshCw />} Look again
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
            <Slider screen={sc} kind="brightness" fail={fail} />
            <Slider screen={sc} kind="contrast" fail={fail} />
            <Slider screen={sc} kind="volume" fail={fail} />
            {sc.inputs.length > 1 && (
              <div className="mc-row">
                <span className="muted">Input</span>
                {ask?.id === sc.id ? (
                  <div className="row">
                    <button className="btn sm danger" autoFocus onClick={() => switchTo(sc, ask.input)}>
                      Show {inputName(ask.input)} on this monitor
                    </button>
                    <button className="btn sm ghost" onClick={() => setAsk(null)}>
                      Stay
                    </button>
                  </div>
                ) : (
                  <div className="row">
                    <Seg label={`${sc.name} input`} value={sc.input ?? 0} onChange={(input) => input !== sc.input && setAsk({ id: sc.id, input })} options={sc.inputs.map((i) => ({ value: i, label: inputName(i) }))} />
                  </div>
                )}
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
  blurb: "Brightness, contrast and input.",
  icon: Monitor,
  group: "Screen",
  platforms: ["windows"],
  status: "ready",
  words: ["change monitor input", "power display", "brightness", "ddc", "contrast", "input source", "monitor"],
  Comp: MonitorControls,
};
