import { Pin } from "../../ui/icons";
import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { Spinner } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";
import { appName } from "./wk/apps";

export type PinWin = { handle: number; title: string; app: string; pinned: boolean };

/** For the command bar: pin or unpin whatever window is in front. */
export const pinFront = () => api.tool<PinWin>("pin-on-top", "toggle_front");

/** Pinned ones first, then by app and title, so rows don't move about as you
 *  switch windows. */
const inOrder = (wins: PinWin[]) =>
  [...wins].sort((a, b) => Number(b.pinned) - Number(a.pinned) || appName(a.app).localeCompare(appName(b.app)) || a.title.localeCompare(b.title));

function PinOnTop({ fail }: ToolCtx) {
  const [wins, setWins] = useState<PinWin[] | null>(null);
  const onFail = useRef(fail);
  onFail.current = fail;
  const load = () => api.tool<PinWin[]>("pin-on-top", "windows").then(setWins);
  useEffect(() => {
    load().catch((e) => (setWins([]), onFail.current(e)));
    const t = window.setInterval(() => void load().catch(() => {}), 3000);
    return () => window.clearInterval(t);
  }, []);
  const toggle = (w: PinWin) =>
    void api
      .tool<PinWin>("pin-on-top", "toggle", { handle: w.handle })
      .then(load)
      .catch(fail);

  return (
    <div className="pin-tool">
      <p className="faint">Click a window to keep it above all the others. Or open the command bar over any window and type “pin”.</p>
      {!wins && <Spinner />}
      <ul className="list pin-list">
        {inOrder(wins ?? []).map((w) => (
          <li key={w.handle}>
            <button className={`pin-row ${w.pinned ? "on" : ""}`} aria-pressed={w.pinned} onClick={() => toggle(w)}>
              <Pin solid={w.pinned} aria-hidden />
              <span className="grow pin-text">
                <span className="truncate">{w.title}</span>
                <span className="faint truncate">{appName(w.app)}</span>
              </span>
              <span className="faint pin-does">{w.pinned ? "Unpin" : "Pin on top"}</span>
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
  group: "Windows",
  platforms: ["windows", "linux"],
  linuxNeeds: "above",
  status: "ready",
  words: ["keep window visible", "always on top", "float window", "pin window", "keep on top"],
  Comp: PinOnTop,
};
