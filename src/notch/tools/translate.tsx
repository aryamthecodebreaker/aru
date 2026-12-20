import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, Languages } from "lucide-react";
import { useState } from "react";
import { useSettings } from "../../lib/hooks";
import { LANGS, translateUrl } from "../../lib/translate";
import type { ToolCtx, ToolDef } from "./types";

const INDIAN = 20; // LANGS lists the Indian languages first
const QUICK = ["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "en"];

/** Aru has no translator of its own (no AI, no keys, no servers): this hands
 *  the text to Google Translate in your browser. */
function Translate({ flash }: ToolCtx) {
  const { s, set } = useSettings();
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const to = LANGS.find((l) => l.code === (picked ?? s["tool.translate.to"])) ?? LANGS[0];
  const pick = (code: string) => {
    setPicked(code);
    void set("tool.translate.to", code);
  };
  const go = () => {
    const t = text.trim();
    if (!t) return;
    void openUrl(translateUrl(t, to)).catch(() => flash("Couldn't open the browser"));
  };
  return (
    <div className="tr">
      <textarea
        className="field"
        rows={3}
        placeholder="Type or paste text in any language"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && go()}
        aria-label="Text to translate"
        autoFocus
      />
      <div className="row tr-quick" role="group" aria-label="Quick pick">
        {QUICK.map((c) => {
          const l = LANGS.find((x) => x.code === c)!;
          return (
            <button key={c} className={`btn sm ${to.code === c ? "primary" : "ghost"}`} aria-pressed={to.code === c} onClick={() => pick(c)}>
              {l.name}
            </button>
          );
        })}
      </div>
      <div className="row tr-to">
        <label className="muted" htmlFor="tr-lang">
          To
        </label>
        <select id="tr-lang" className="field" value={to.code} onChange={(e) => pick(e.target.value)}>
          <optgroup label="Indian languages">
            {LANGS.slice(0, INDIAN).map((l) => (
              <option key={l.code} value={l.code}>
                {l.name}
              </option>
            ))}
          </optgroup>
          <optgroup label="More languages">
            {LANGS.slice(INDIAN).map((l) => (
              <option key={l.code} value={l.code}>
                {l.name}
              </option>
            ))}
          </optgroup>
        </select>
        <button className="btn primary sm" onClick={go} disabled={!text.trim()}>
          <ExternalLink /> Translate in browser
        </button>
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
  blurb: "Hindi, Tamil, Bengali and 44 more, in your browser.",
  icon: Languages,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["translate text", "language", "hindi", "tamil", "telugu", "bengali", "marathi", "translator"],
  Comp: Translate,
};
