import { ClipboardType } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { PASTE_AS, type PasteAs as PasteAsKind } from "../../lib/pasteas";
import { createSession, createStore } from "../../lib/store";
import type { ToolCtx, ToolDef } from "./types";

/** Text handed over from the Clipboard panel ("Paste as…" on a copy). */
export const pasteSource = createStore<string | null>(null);

type Made = { id: string; label: string; text: string };
const GROUPS = [...new Set(PASTE_AS.map((p) => p.group))];

const useText = createSession("");
const useMade = createSession<Made | null>(null);
/** The copy the text came from, or the one made here: a newer one replaces it. */
const useSeen = createSession("");

const newestCopy = async () => {
  const all = await api.clipHistory();
  return (all.find((c) => !c.pinned) ?? all[0])?.text ?? "";
};

function PasteAs({ flash, fail }: ToolCtx) {
  const handed = pasteSource.use();
  const [text, setText] = useText();
  const [made, setMade] = useMade();
  const [seen, setSeen] = useSeen();
  const [err, setErr] = useState<{ id: string; why: string } | null>(null);
  const start = (from: string) => {
    setText(from);
    setSeen(from);
    setMade(null);
    setErr(null);
  };
  // Start from the newest copy unless the Clipboard panel handed one over.
  useEffect(() => {
    if (handed != null) {
      start(handed);
      pasteSource.set(null);
      return;
    }
    void newestCopy().then((c) => c && c !== seen && pasteSource.get() == null && start(c)).catch(() => {});
  }, [handed]);

  const apply = async ({ id, label, run }: PasteAsKind) => {
    setErr(null);
    let out: string;
    try {
      out = run(text);
    } catch (e) {
      setMade(null);
      return setErr({ id, why: errText(e) });
    }
    try {
      await api.clipCopy(out);
      setSeen(out);
      setMade({ id, label, text: out });
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="pasteas">
      <div className="pasteas-panes">
        <section>
          <div className="row">
            <h2 className="bay-h grow">Text</h2>
            <button className="btn ghost sm" onClick={() => void newestCopy().then((c) => (c ? start(c) : flash("Nothing copied yet")), fail)}>
              Use latest copy
            </button>
          </div>
          <textarea
            className="field mono"
            value={text}
            onChange={(e) => (setText(e.target.value), setMade(null), setErr(null))}
            placeholder="Copy some text, or type it here"
            aria-label="Text to change"
            spellCheck={false}
          />
        </section>
        <section>
          <div className="row">
            <h2 className="bay-h grow">{made ? `Copied: ${made.label}` : "Result"}</h2>
            {made && (
              <button className="btn ghost sm" onClick={() => (setText(made.text), setMade(null))} title="Make this the text, to change it again">
                Change it again
              </button>
            )}
          </div>
          {err ? (
            <p className="pasteas-out pasteas-err" role="alert">
              {err.why}
            </p>
          ) : (
            <pre className="pasteas-out">{made ? made.text.slice(0, 5000) : <span className="faint">Pick a format below. The result is copied for you.</span>}</pre>
          )}
        </section>
      </div>
      <div className="pasteas-kinds">
        {GROUPS.map((g) => (
          <div key={g} className="pasteas-group" role="group" aria-label={g}>
            <span className="faint">{g}</span>
            {PASTE_AS.filter((p) => p.group === g).map((p) => (
              <button key={p.id} className="btn sm" aria-pressed={(made ?? err)?.id === p.id} disabled={!text} onClick={() => void apply(p)}>
                {p.label}
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

export const tool: ToolDef = {
  id: "paste-as",
  name: "Paste as",
  blurb: "Copied text as JSON, a list, another case.",
  icon: ClipboardType,
  group: "Text",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["format json", "plain text", "advanced paste", "json", "uppercase", "lowercase", "title case", "base64", "url encode", "sort lines"],
  Comp: PasteAs,
};
