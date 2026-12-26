import { plural } from "../../lib/format";
import { AlertTriangle, ArrowRight, ExternalLink, FileCode, FolderOpen, Import, KeyRound } from "../../ui/icons";
import { useEffect, useState } from "react";
import { createSession } from "../../lib/store";
import { Notice, Seg, Spinner, Switch } from "../../ui/controls";
import { baseName, errText, ft, pickFiles } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/registry_viewer.rs.

type Value = { name: string; kind: string; data: string; delete: boolean; current: string | null; same: boolean | null };
type Key = { path: string; delete: boolean; values: Value[]; exists: boolean | null };
type Parsed = { version: string; keys: Key[]; problems: { line: number; message: string }[]; needs_admin: boolean };
type Opened = { path: string; text: string; parsed: Parsed };

function status(k: Key, v?: Value): { label: string; cls: string } {
  if (v) {
    if (v.delete) return v.current == null && k.exists !== null ? { label: "Already gone", cls: "same" } : { label: "Removes", cls: "del" };
    if (v.same) return { label: "Same", cls: "same" };
    if (v.current != null) return { label: "Changes", cls: "chg" };
    return { label: "Adds", cls: "add" };
  }
  if (k.delete) return { label: k.exists === false ? "Already gone" : "Removes key", cls: k.exists === false ? "same" : "del" };
  if (k.exists === false) return { label: "New key", cls: "add" };
  return { label: "", cls: "" };
}

const useFile = createSession<string | null>(null);
const useText = createSession("");

function RegistryViewer({ flash }: ToolCtx) {
  const [file, setFile] = useFile();
  const [text, setText] = useText();
  const [parsed, setParsed] = useState<Parsed | null>(null);
  // The text the preview shows. Import waits for it, so you only ever import what you've seen.
  const [shown, setShown] = useState<string | null>(null);
  const preview = (of: string, p: Parsed) => {
    setParsed(p);
    setShown(of);
  };
  const [view, setView] = useState<"preview" | "text">("preview");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [onlyChanges, setOnlyChanges] = useState(false);

  // Re-read the text a moment after editing stops.
  useEffect(() => {
    if (!text.trim()) return setParsed(null);
    let live = true;
    const t = window.setTimeout(
      () =>
        void ft<Parsed>("registry-viewer", "parse", { text })
          .then((p) => live && preview(text, p))
          .catch((e) => live && setErr(errText(e))),
      250,
    );
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [text]);

  const open = async () => {
    try {
      const [p] = await pickFiles({ multiple: false, filters: [{ name: "Registry files", extensions: ["reg"] }] });
      if (!p) return;
      const o = await ft<Opened>("registry-viewer", "open", { path: p });
      setFile(o.path);
      setText(o.text);
      preview(o.text, o.parsed);
      setErr(null);
      setView("preview");
    } catch (e) {
      setErr(errText(e));
    }
  };
  const importNow = async () => {
    setConfirm(false);
    setBusy(true);
    setErr(null);
    try {
      await ft("registry-viewer", "import", { text });
      flash("Added to the registry", parsed ? plural(parsed.keys.length, "key") : undefined);
      preview(text, await ft<Parsed>("registry-viewer", "parse", { text }));
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const jump = (key: string) => ft("registry-viewer", "jump", { key }).catch((e) => setErr(errText(e)));

  const values = parsed?.keys.reduce((n, k) => n + k.values.length, 0) ?? 0;
  const changes = parsed?.keys.reduce((n, k) => n + (status(k).cls && status(k).cls !== "same" ? 1 : 0) + k.values.filter((v) => !["same", ""].includes(status(k, v).cls)).length, 0) ?? 0;

  return (
    <div className="ft reg">
      <div className="row wrap">
        <button className="btn sm" onClick={() => void open()}>
          <FolderOpen /> Open .reg file
        </button>
        <strong className="truncate grow" title={file ?? ""}>
          {file ? baseName(file) : text ? "Pasted text" : ""}
        </strong>
        {text && view === "preview" && (
          <label className="row ft-toggle">
            <Switch on={onlyChanges} onChange={setOnlyChanges} label="Only what would change" />
            <span>Only what would change</span>
          </label>
        )}
        {text && <Seg label="View" value={view} onChange={setView} options={[{ value: "preview", label: "Preview" }, { value: "text", label: "Text" }]} />}
      </div>
      {err && <Notice>{err}</Notice>}
      {parsed && parsed.problems.length > 0 && (
        <Notice>
          <AlertTriangle width={13} /> {parsed.problems.slice(0, 3).map((p) => `Line ${p.line}: ${p.message}`).join(" · ")}
          {parsed.problems.length > 3 ? ` · and ${parsed.problems.length - 3} more` : ""}
        </Notice>
      )}
      {view === "text" || !text ? (
        <textarea
          className="field reg-text ft-scroll"
          value={text}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
          placeholder={"Open a .reg file, or paste one here:\n\nWindows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Example]\n\"Setting\"=dword:00000001"}
          aria-label=".reg file text"
        />
      ) : !parsed ? (
        <Spinner />
      ) : (
        <div className="ft-scroll reg-keys">
          {parsed.keys.map((k, i) => {
            const ks = status(k);
            const vals = k.values.filter((v) => !onlyChanges || !["same"].includes(status(k, v).cls));
            if (onlyChanges && !vals.length && (!ks.cls || ks.cls === "same")) return null;
            return (
              <div key={i} className="reg-key">
                <div className="row">
                  <KeyRound width={14} className="faint" />
                  <span className="truncate grow reg-path" title={k.path}>
                    {k.path}
                  </span>
                  {ks.label && <span className={`reg-chip ${ks.cls}`}>{ks.label}</span>}
                  <button className="icon-btn" aria-label="Open in Registry Editor" title="Open in Registry Editor" onClick={() => void jump(k.path)}>
                    <ExternalLink />
                  </button>
                </div>
                {vals.length > 0 && (
                  <table className="reg-vals">
                    <tbody>
                      {vals.map((v, j) => {
                        const s = status(k, v);
                        return (
                          <tr key={j}>
                            <td className="reg-name">{v.name || "(Default)"}</td>
                            <td className="faint">{v.delete ? "" : v.kind}</td>
                            <td className="reg-data">
                              {(s.cls === "chg" || s.cls === "del") && v.current != null && (
                                <>
                                  <s className="faint pre">{v.current}</s>
                                  {s.cls === "chg" && <ArrowRight width={12} aria-label="becomes" />}
                                </>
                              )}
                              {!v.delete && <span className="pre">{v.data}</span>}
                            </td>
                            <td>{s.label && <span className={`reg-chip ${s.cls}`}>{s.label}</span>}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )}
              </div>
            );
          })}
          {parsed.keys.length === 0 && <p className="muted">No keys in this file.</p>}
          {onlyChanges && changes === 0 && parsed.keys.length > 0 && <p className="muted">Nothing would change: your registry already matches this file.</p>}
        </div>
      )}
      <div className="row">
        <span className="faint grow">{parsed ? `${plural(parsed.keys.length, "key")} · ${plural(values, "value")} · ${plural(changes, "change")}${parsed.needs_admin ? " · needs administrator" : ""}` : "Nothing is changed until you press Import."}</span>
        {confirm ? (
          <>
            <span className="err">Make {changes} {changes === 1 ? "change" : "changes"} to the registry?</span>
            <button className="btn sm danger" autoFocus disabled={shown !== text} onClick={() => void importNow()}>
              Yes, import
            </button>
            <button className="btn sm ghost" onClick={() => setConfirm(false)}>
              Cancel
            </button>
          </>
        ) : (
          <button className="btn sm primary" onClick={() => setConfirm(true)} disabled={busy || shown !== text || !parsed || parsed.problems.length > 0 || parsed.keys.length === 0}>
            {busy ? <Spinner size={14} /> : <Import />} Import
          </button>
        )}
      </div>
    </div>
  );
}

export const tool: ToolDef = {
  id: "registry-viewer",
  name: "Registry file viewer",
  blurb: "See what a .reg file changes.",
  icon: FileCode,
  group: "Developer",
  platforms: ["windows"],
  status: "ready",
  words: ["inspect reg files", "registry preview", "reg file", "regedit", "registry editor"],
  Comp: RegistryViewer,
};
