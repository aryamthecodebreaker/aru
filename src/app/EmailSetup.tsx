import { Check } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { createStore } from "../lib/store";
import { Led } from "../ui/Led";
import { AddAccount } from "./AddAccount";

/** Open from anywhere: first run, Settings, the command bar ("gmail"). */
export const setupOpen = createStore(false);

/**
 * The email setup guide: adding Gmail (Sign in with Google, step by step) or
 * any other mail, in its own roomy window instead of squeezed into the tour.
 * Always reopenable, so closing it is never a dead end.
 */
export function EmailSetup({ onClose, goInbox }: { onClose: () => void; goInbox: () => void }) {
  const title = useRef<HTMLHeadingElement>(null);
  const [connected, setConnected] = useState<string | null>(null);
  // The address box has the focus first; once connected, the news does.
  useEffect(() => {
    if (connected) title.current?.focus();
  }, [connected]);

  useEffect(() => {
    // Esc closes, but not while typing (it would throw away the guide mid-step).
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]");
      if (e.key === "Escape" && !typing) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="tour-scrim">
      <section className="tour setup" role="dialog" aria-modal="true" aria-labelledby="setup-title">
        <header className="tour-head">
          <Led text={connected ? "CONNECTED" : "ADD EMAIL"} dot={3} label={connected ? "Connected" : "Add email"} className="grow" />
        </header>
        <div className="tour-body">
          <h2 id="setup-title" tabIndex={-1} ref={title}>{connected ? "You're all set" : "Add your email"}</h2>
          {connected ? (
            <div className="tour-status ok" role="status">
              <Check aria-hidden /> {connected} is connected. New mail and your next meeting show on the notch.
            </div>
          ) : (
            <>
              <p className="muted">Type your address and follow the steps. Gmail signs in with Google; other mail uses an app password. It all stays on this computer.</p>
              <AddAccount onAdded={(email) => setConnected(email)} />
            </>
          )}
        </div>
        <footer className="tour-foot">
          {!connected && <span className="faint setup-later">Come back any time: Settings, or type gmail in the command bar.</span>}
          <span className="grow" />
          {connected ? (
            <button
              className="btn primary"
              onClick={() => {
                onClose();
                goInbox();
              }}
            >
              Open my inbox
            </button>
          ) : (
            <button className="btn ghost" onClick={onClose}>
              Later
            </button>
          )}
        </footer>
      </section>
    </div>
  );
}
