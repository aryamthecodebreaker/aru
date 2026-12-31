// Small answers to a click, shared by the panels: "Copied" after a copy, and
// Undo after a delete.
import { Check, Copy, Undo2 } from "../ui/icons";
import { useEffect, useRef, useState } from "react";
import { api, errText } from "../lib/api";
import { createStore } from "../lib/store";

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

/** Keep one undo offer per panel, even if the board closes and reopens.
 *  Store the deleted value, not a callback bound to an unmounted panel. */
export function createUndo<T>() {
  const pending = createStore<{ label: string; value: T; expiresAt: number } | null>(null);
  let timer: number | undefined;
  const clearUndo = () => {
    window.clearTimeout(timer);
    pending.set(null);
  };
  const offerUndo = (label: string, value: T) => {
    window.clearTimeout(timer);
    const offer = { label, value, expiresAt: Date.now() + UNDO_MS };
    pending.set(offer);
    timer = window.setTimeout(() => {
      if (pending.get() === offer) clearUndo();
    }, UNDO_MS);
  };
  return function useUndo(restore: (value: T) => unknown) {
    const offer = pending.use();
    const undo: Undo | null = offer && Date.now() < offer.expiresAt ? {
      label: offer.label,
      run: () => {
        if (pending.get() !== offer || Date.now() >= offer.expiresAt) return;
        clearUndo();
        return restore(offer.value);
      },
    } : null;
    return { undo, offerUndo, clearUndo };
  };
}

export function UndoBar({ undo }: { undo: Undo | null }) {
  if (!undo) return null;
  return (
    <div className="undo-bar" role="status">
      <span className="grow truncate">{undo.label}</span>
      <button
        type="button"
        className="btn sm"
        onClick={() => void undo.run()}
      >
        <Undo2 /> Undo
      </button>
    </div>
  );
}
