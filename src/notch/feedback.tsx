// Small answers to a click, shared by the panels: "Copied" after a copy, and
// Undo after a delete.
import { Check, Copy, Undo2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText } from "../lib/api";

const COPIED_MS = 1200;
const UNDO_MS = 8000;

/** Copy text and remember what was copied for a moment. Only reports success
 *  after the clipboard accepts it, and an older copy's timeout never clears
 *  the feedback for a newer one. */
export function useCopyFeedback() {
  const [copied, setCopied] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const copy = async (value: string) => {
    window.clearTimeout(timer.current);
    setCopied(null);
    setError(null);
    try {
      await api.clipCopy(value);
      window.clearTimeout(timer.current);
      setCopied(value);
      timer.current = window.setTimeout(() => setCopied(null), COPIED_MS);
      return true;
    } catch (e) {
      setError(errText(e));
      return false;
    }
  };
  return { copied, copy, error };
}

/** The copy icon, or a tick just after copying. */
export function CopyMark({ done }: { done: boolean }) {
  return done ? <Check className="amber" /> : <Copy />;
}

export type Undo = { label: string; run: () => unknown };

/** One-click deletes can be taken back for a few seconds. */
export function useUndo() {
  const [undo, setUndo] = useState<Undo | null>(null);
  useEffect(() => {
    if (!undo) return;
    const id = window.setTimeout(() => setUndo(null), UNDO_MS);
    return () => window.clearTimeout(id);
  }, [undo]);
  return { undo, offerUndo: (label: string, run: () => unknown) => setUndo({ label, run }), clearUndo: () => setUndo(null) };
}

export function UndoBar({ undo, onDone }: { undo: Undo | null; onDone: () => void }) {
  if (!undo) return null;
  return (
    <div className="undo-bar" role="status">
      <span className="grow truncate">{undo.label}</span>
      <button
        type="button"
        className="btn sm"
        onClick={() => {
          onDone();
          undo.run();
        }}
      >
        <Undo2 /> Undo
      </button>
    </div>
  );
}
