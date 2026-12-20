import { Copy, ScanText } from "lucide-react";
import { useState } from "react";
import { api, errText } from "../../lib/api";
import { useJsonSetting } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import type { ToolCtx, ToolDef } from "./types";

type Grab = { text?: string; cancelled?: boolean };
type Recent = { text: string; at: number };

/** Runs a grab and reports on the notch. Shared by the tile's screen and the command bar. */
export async function grabText(flash: ToolCtx["flash"]): Promise<string | null> {
  try {
    const r = await api.tool<Grab>("text-grab", "grab");
    if (r.cancelled) return null;
    if (!r.text) {
      flash("No text found", "Try a bigger box around the words.");
      return null;
    }
    flash("Text copied", r.text.replace(/\s+/g, " ").slice(0, 80));
    return r.text;
  } catch (e) {
    flash("Text grab didn't work", errText(e));
    return null;
  }
}

function TextGrab({ flash }: ToolCtx) {
  const [recent, setRecent] = useJsonSetting<Recent[]>("tool.text-grab.recent", []);
  const [busy, setBusy] = useState(false);
  const go = async () => {
    setBusy(true);
    const t = await grabText(flash);
    setBusy(false);
    if (t) void setRecent([{ text: t, at: Date.now() }, ...recent.filter((r) => r.text !== t)].slice(0, 10));
  };
  return (
    <div className="grab-tool">
      <div className="row">
        <button className="btn primary" onClick={() => void go()} disabled={busy}>
          <ScanText /> {busy ? "Drag a box around the text…" : "Grab text from the screen"}
        </button>
        <span className="faint grow">Esc cancels. The text lands on your clipboard. Or type “grab text” in the command bar.</span>
      </div>
      {IS_MAC && <p className="faint">The first time, macOS asks to let Aru record the screen. Allow it, then try again.</p>}
      <ul className="list grab-list">
        {recent.map((r) => (
          <li key={r.at} className="pin-row">
            <pre className="grow grab-text">{r.text}</pre>
            <button className="icon-btn" aria-label="Copy again" title="Copy again" onClick={() => void api.clipCopy(r.text).then(() => flash("Copied"))}>
              <Copy />
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

export const tool: ToolDef = {
  id: "text-grab",
  name: "Text grab",
  blurb: "Drag a box over anything on screen and copy its text.",
  icon: ScanText,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["copy text from image", "ocr", "grab text", "copy text from screen", "text extractor", "screenshot text", "read text"],
  Comp: TextGrab,
};
