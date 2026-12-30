import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useDialogFocus } from "../lib/dialog";
import { FORM, aboutLine, formLink, githubLink, withAbout } from "../lib/feedback";
import { useAsync } from "../lib/hooks";
import { OS_NAME } from "../lib/platform";
import { createSession } from "../lib/store";
import { X } from "../ui/icons";

/** Kept until Aru quits, so closing the box by accident loses nothing. */
const useDraft = createSession("");

/** Something wrong? Tell us: a box to type in, then the browser to send it from. */
export function Feedback({ onClose }: { onClose: () => void }) {
  const box = useDialogFocus<HTMLDivElement>();
  const [text, setText] = useDraft();
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const version = useAsync(() => api.updateStatus(), []).data?.current;
  const about = aboutLine(version, OS_NAME);
  const words = text.trim();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.isComposing) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const go = async (to: "form" | "github") => {
    const { url, left } = to === "form" ? formLink(words, about) : githubLink(words, version, OS_NAME);
    const copied = left && (await api.clipCopy(to === "form" ? withAbout(words, about) : words).then(() => true, () => false));
    if (left && !copied) return setNote({ ok: false, text: "That’s too long to fill in for you, and Aru couldn’t copy it. Try a shorter message." });
    const press = to === "form" ? "Press Submit there to send it." : "Press Create there to send it.";
    await openUrl(url).then(
      () => setNote({ ok: true, text: left ? `Your message is long, so Aru copied it. Paste it into the page in your browser. ${press}` : `It’s filled in, in your browser. ${press}` }),
      () => setNote({ ok: false, text: "Couldn’t open your browser" }),
    );
  };

  return (
    <div className="scrim">
      <div ref={box} tabIndex={-1} className="ev-card feedback" role="dialog" aria-modal aria-labelledby="feedback-title">
        <div className="row">
          <h2 id="feedback-title" className="grow">Something wrong? Tell us</h2>
          <button className="icon-btn" aria-label="Close" onClick={onClose}>
            <X />
          </button>
        </div>
        <textarea
          className="field"
          rows={6}
          autoFocus
          aria-label="What happened, or what would you like?"
          placeholder="What happened, or what would you like? Any language is fine."
          value={text}
          onChange={(e) => (setText(e.target.value), setNote(null))}
        />
        <p className="faint">
          Adds only “{about}”. We get nothing until you press send in your browser. Please leave out passwords and private mail.
        </p>
        {note && <p className={note.ok ? "muted" : "err"} role={note.ok ? "status" : "alert"}>{note.text}</p>}
        <div className="row">
          <span className="grow" />
          <button className={FORM.url ? "btn ghost" : "btn primary"} disabled={!words} onClick={() => void go("github")}>
            {FORM.url ? "Use GitHub instead" : "Continue on GitHub"}
          </button>
          {FORM.url && (
            <button className="btn primary" disabled={!words} onClick={() => void go("form")}>
              Continue in browser
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
