import { useEffect, useState } from "react";
import { api, errText, on, type Restart } from "../lib/api";
import { useDialogFocus } from "../lib/dialog";

/** The restart that's going on, wherever it was started. */
export function useRestart(): Restart | null {
  const [r, setR] = useState<Restart | null>(null);
  useEffect(() => {
    let heard = false;
    const un = on<Restart | null>("procs:restart", (v) => {
      heard = true;
      setR(v);
    });
    api.procsRestartNow().then((v) => heard || setR(v)).catch(() => {});
    return un;
  }, []);
  return r;
}

export const restartAsks = (r: Restart | null) => r?.stage === "sure" || r?.stage === "asking";

/** Over the whole board: closing an app that may have unsaved work. */
export function RestartAsk({ r }: { r: Restart }) {
  const box = useDialogFocus<HTMLDivElement>();
  const [sent, setSent] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const say = (answer: "yes" | "wait" | "stop") => {
    setSent(true);
    api.procsRestartAnswer(r.id, answer).catch((e) => {
      setErr(errText(e));
      setSent(false);
    });
  };
  const open = r.stage === "asking";
  return (
    <div className="quest-scrim">
      <div
        className="quest"
        ref={box}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="ask-title"
        aria-describedby="ask-why"
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key !== "Escape" || sent) return;
          e.stopPropagation();
          say("stop");
        }}
      >
        <h2 id="ask-title">{open ? "Restart without saving?" : `Restart ${r.name}?`}</h2>
        <p id="ask-why">{r.why}</p>
        {err && <p className="quest-err">{err}</p>}
        <div className="quest-row">
          <button className="btn ghost" disabled={sent} onClick={() => say("stop")}>
            Cancel
          </button>
          <span className="grow" />
          {open && (
            <button className="btn" disabled={sent} onClick={() => say("wait")}>
              Save first
            </button>
          )}
          <button className="btn danger" disabled={sent} onClick={() => say("yes")}>
            {open ? "Yes, restart anyway" : "Yes, restart it"}
          </button>
        </div>
      </div>
    </div>
  );
}
