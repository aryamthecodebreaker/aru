import { ClipboardType } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { PASTE_AS } from "../../lib/pasteas";
import { createStore } from "../../lib/store";
import type { ToolCtx, ToolDef } from "./types";

/** Text handed over from the Clipboard panel ("Paste as…" on a copy). */
export const pasteSource = createStore<string | null>(null);

function PasteAs({ flash }: ToolCtx) {
  const handed = pasteSource.use();
  const [text, setText] = useState(handed ?? "");
  const [out, setOut] = useState<{ label: string; text: string } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  // Start from the newest copy unless the Clipboard panel handed one over.
  useEffect(() => {
    if (handed != null) {
      setText(handed);
      pasteSource.set(null);
      return;
    }
    if (!text) void api.clipHistory().then((c) => setText((t) => t || (c.find((x) => !x.pinned) ?? c[0])?.text || "")).catch(() => {});
  }, [handed]);

  const apply = async (id: string, label: string) => {
    setErr(null);
    try {
      const t = PASTE_AS.find((p) => p.id === id)!.run(text);
      await api.clipCopy(t);
      setOut({ label, text: t });
      flash("Copied", `${label}, ready to paste`);
    } catch (e) {
      setOut(null);
      setErr(e instanceof Error ? e.message : errText(e));
    }
  };
  const groups = [...new Set(PASTE_AS.map((p) => p.group))];

  return (
    <div className="pasteas">
      <textarea className="field pasteas-src" value={text} onChange={(e) => setText(e.target.value)} placeholder="Copy some text, or type it here" aria-label="Text to change" rows={5} />
      {groups.map((g) => (
        <div key={g} className="pasteas-group">
          <span className="faint">{g}</span>
          <div className="row wrap">
            {PASTE_AS.filter((p) => p.group === g).map((p) => (
              <button key={p.id} className="btn sm" disabled={!text} onClick={() => void apply(p.id, p.label)}>
                {p.label}
              </button>
            ))}
          </div>
        </div>
      ))}
      {err && <p className="pasteas-err">{err}</p>}
      {out && (
        <div className="pasteas-out">
          <span className="faint">Copied as {out.label}. Paste it anywhere.</span>
          <pre>{out.text.slice(0, 2000)}</pre>
        </div>
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "paste-as",
  name: "Paste as",
  blurb: "Copy text as plain text, tidy JSON, another case, sorted lines and more.",
  icon: ClipboardType,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["format json", "plain text", "advanced paste", "json", "uppercase", "lowercase", "title case", "base64", "url encode", "sort lines"],
  Comp: PasteAs,
};
