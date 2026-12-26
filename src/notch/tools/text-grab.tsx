import { Copy, ScanText, Trash2, WrapText } from "../../ui/icons";
import { useState } from "react";
import { api, errText } from "../../lib/api";
import { relative } from "../../lib/format";
import { useAsync, useJsonSetting } from "../../lib/hooks";
import { IS_LINUX, IS_MAC } from "../../lib/platform";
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

function TextGrab({ flash, fail }: ToolCtx) {
  const [recent, setRecent] = useJsonSetting<Recent[]>("tool.text-grab.recent", []);
  const [busy, setBusy] = useState(false);
  const needs = useAsync(async () => (IS_LINUX ? await api.tool<string | null>("text-grab", "needs") : null), []);
  const go = async () => {
    setBusy(true);
    const t = await grabText(flash);
    setBusy(false);
    if (t) void setRecent([{ text: t, at: Date.now() }, ...recent.filter((r) => r.text !== t)].slice(0, 10)).catch(fail);
  };
  const copy = (text: string, how: string) => void api.clipCopy(text).then(() => flash("Copied", how), fail);
  return (
    <div className="grab-tool">
      <div className="sk-card grab-go">
        <button className="btn primary" onClick={() => void go()} disabled={busy}>
          <ScanText /> {busy ? "Drag a box around the text…" : "Grab text from the screen"}
        </button>
        <span className="faint grow">Works on pictures, videos and PDFs. Esc cancels. Or type “grab text” in the command bar.</span>
      </div>
      {needs.data && (
        <div className="notice info grab-needs">
          <span className="grow">
            Tesseract reads the words, and it isn't installed here yet: <code className="mono">{needs.data}</code>
          </span>
          <button className="btn sm" onClick={() => copy(needs.data!, "Paste it into a terminal to install")}>
            <Copy /> Copy
          </button>
        </div>
      )}
      {IS_MAC && <p className="faint">The first time, macOS asks to let Aru record the screen. Allow it, then try again.</p>}
      {recent.length === 0 && <p className="muted">The text goes straight to your clipboard, and your last ten grabs stay here to copy again.</p>}
      <ul className="list grab-list">
        {recent.map((r) => (
          <li key={r.at} className="grab-row">
            <button className="grow" onClick={() => copy(r.text, "Ready to paste")} title="Click to copy">
              <span className="grab-text">{r.text}</span>
              <span className="faint">{relative(r.at)}</span>
            </button>
            {/\n/.test(r.text) && (
              <button className="icon-btn" aria-label="Copy as one line" title="Copy as one line" onClick={() => copy(r.text.replace(/\s+/g, " ").trim(), "As one line, ready to paste")}>
                <WrapText />
              </button>
            )}
            <button className="icon-btn" aria-label="Remove" title="Remove" onClick={() => void setRecent(recent.filter((x) => x !== r)).catch(fail)}>
              <Trash2 />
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
  blurb: "Copy words from anything on screen.",
  icon: ScanText,
  group: "Text",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "screen",
  status: "ready",
  words: ["copy text from image", "ocr", "grab text", "copy text from screen", "text extractor", "screenshot text", "read text"],
  Comp: TextGrab,
};
