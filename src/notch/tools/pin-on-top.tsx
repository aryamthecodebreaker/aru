import { Pin, PinOff, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import type { ToolCtx, ToolDef } from "./types";

export type PinWin = { handle: number; title: string; app: string; pinned: boolean };

/** For the command bar: pin or unpin whatever window is in front. */
export const pinFront = () => api.tool<PinWin>("pin-on-top", "toggle_front");

function PinOnTop({ flash }: ToolCtx) {
  const [wins, setWins] = useState<PinWin[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () =>
    void api
      .tool<PinWin[]>("pin-on-top", "windows")
      .then(setWins)
      .catch((e) => setErr(errText(e)));
  useEffect(() => {
    load();
    const t = window.setInterval(load, 3000);
    return () => window.clearInterval(t);
  }, []);
  const toggle = (w: PinWin) =>
    void api
      .tool<PinWin>("pin-on-top", "toggle", { handle: w.handle })
      .then((r) => {
        flash(r.pinned ? "Pinned on top" : "Unpinned", r.title);
        load();
      })
      .catch((e) => setErr(errText(e)));

  return (
    <div className="pin-tool">
      <div className="row">
        <p className="faint grow">Pick a window to keep above all the others. Or open the command bar over any window and type “pin”.</p>
        <button className="icon-btn" aria-label="Refresh" title="Refresh" onClick={load}>
          <RefreshCw />
        </button>
      </div>
      {err && <p className="pasteas-err">{err}</p>}
      <ul className="list pin-list">
        {(wins ?? []).map((w) => (
          <li key={w.handle} className={`pin-row ${w.pinned ? "on" : ""}`}>
            <div className="grow pin-text">
              <span className="truncate">{w.title}</span>
              <span className="faint truncate">{w.app}</span>
            </div>
            <button className={`btn sm ${w.pinned ? "primary" : ""}`} onClick={() => toggle(w)}>
              {w.pinned ? (
                <>
                  <PinOff /> Unpin
                </>
              ) : (
                <>
                  <Pin /> Pin on top
                </>
              )}
            </button>
          </li>
        ))}
      </ul>
      {wins?.length === 0 && <p className="muted">No open windows.</p>}
    </div>
  );
}

export const tool: ToolDef = {
  id: "pin-on-top",
  name: "Pin on top",
  blurb: "Keep any window above all the others.",
  icon: Pin,
  platforms: ["windows"],
  status: "ready",
  words: ["keep window visible", "always on top", "float window", "pin window", "keep on top"],
  Comp: PinOnTop,
};
