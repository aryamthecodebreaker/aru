import { openUrl } from "@tauri-apps/plugin-opener";
import { ClipboardPaste, ExternalLink, Languages } from "../../ui/icons";
import { useState } from "react";
import { api } from "../../lib/api";
import { useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { createSession } from "../../lib/store";
import { LANGS, translateUrl } from "../../lib/translate";
import type { ToolCtx, ToolDef } from "./types";

const INDIAN = 20; // LANGS lists the Indian languages first
const QUICK = ["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "en"];

const useText = createSession("");

/** Aru has no translator of its own (no AI, no keys, no servers): this hands
 *  the text to Google Translate in your browser. */
function Translate({ flash, fail }: ToolCtx) {
  const { s, set } = useSettings();
  const [text, setText] = useText();
  const [picked, setPicked] = useState<string | null>(null);
  const to = LANGS.find((l) => l.code === (picked ?? s["tool.translate.to"])) ?? LANGS[0];
  const pick = (code: string) => {
    if (!code) return;
    setPicked(code);
    void set("tool.translate.to", code).catch(fail);
  };
  const go = () => {
    const t = text.trim();
    if (!t) return;
    void openUrl(translateUrl(t, to)).catch(() => fail("Couldn't open the browser"));
  };
  const paste = () =>
    void api
      .clipHistory()
      .then((all) => (all[0] ? setText((all.find((c) => !c.pinned) ?? all[0]).text) : flash("Nothing copied yet")))
      .catch(fail);
  const options = (langs: typeof LANGS) =>
    langs
      .filter((l) => !QUICK.includes(l.code))
      .map((l) => (
        <option key={l.code} value={l.code}>
          {l.name}
        </option>
      ));
  const quick = QUICK.includes(to.code);
  return (
    <div className="tr">
      <textarea
        className="field"
        rows={4}
        placeholder="Type or paste text in any language"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && go()}
        aria-label="Text to translate"
        autoFocus
      />
      <div className="row tr-quick" role="group" aria-label="Translate to">
        <span className="muted">To</span>
        {QUICK.map((c) => (
          <button key={c} className="btn ghost sm" aria-pressed={to.code === c} onClick={() => pick(c)}>
            {LANGS.find((l) => l.code === c)!.name}
          </button>
        ))}
        <select className={`field ${quick ? "" : "on"}`} value={quick ? "" : to.code} onChange={(e) => pick(e.target.value)} aria-label="More languages">
          <option value="">More…</option>
          <optgroup label="Indian languages">{options(LANGS.slice(0, INDIAN))}</optgroup>
          <optgroup label="More languages">{options(LANGS.slice(INDIAN))}</optgroup>
        </select>
      </div>
      <div className="row">
        <button className="btn primary" onClick={go} disabled={!text.trim()} title={IS_MAC ? "⌘ Enter" : "Ctrl + Enter"}>
          <ExternalLink /> Translate to {to.name}
        </button>
        <button className="btn" onClick={paste}>
          <ClipboardPaste /> Paste copied text
        </button>
        {text && (
          <button className="btn ghost" onClick={() => setText("")}>
            Clear
          </button>
        )}
      </div>
      <p className="faint">
        Opens Google Translate in your browser with your text filled in; nothing is sent until you press the button. Quicker: type <code className="mono">translate hello to tamil</code> in the command bar.
      </p>
    </div>
  );
}

export const tool: ToolDef = {
  id: "translate",
  name: "Translate",
  blurb: "Into 47 languages, in your browser.",
  icon: Languages,
  group: "Text",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["translate text", "language", "hindi", "tamil", "telugu", "bengali", "marathi", "translator"],
  Comp: Translate,
};
