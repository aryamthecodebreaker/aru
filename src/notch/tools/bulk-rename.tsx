import { ArrowRight, Replace, Undo2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Notice, Seg, Spinner, Switch } from "../../ui/controls";
import { useJsonSetting } from "../../lib/hooks";
import { errText, ft, PathPicker } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/bulk_rename.rs.

type Opts = {
  find: string;
  replace: string;
  regex: boolean;
  match_case: boolean;
  all: boolean;
  scope: "name" | "ext" | "both";
  case: "" | "lower" | "upper" | "title" | "sentence";
  number: boolean;
  number_start: number;
  number_pad: number;
};
type PlanItem = { from: string; to: string; name_from: string; name_to: string; changed: boolean; problem: string | null };
type Done = { from: string; to: string };
type Outcome = { renamed: Done[]; failed: [string, string][] };

const DEFAULTS: Opts = { find: "", replace: "", regex: false, match_case: false, all: true, scope: "name", case: "", number: false, number_start: 1, number_pad: 2 };

function Toggle({ on, set, label }: { on: boolean; set: (v: boolean) => void; label: string }) {
  return (
    <label className="row ft-toggle">
      <Switch on={on} onChange={set} label={label} />
      <span>{label}</span>
    </label>
  );
}

function BulkRename({ flash }: ToolCtx) {
  const [paths, setPaths] = useState<string[]>([]);
  const [saved, setSaved] = useJsonSetting<Opts>("tool.bulk-rename.opts", DEFAULTS);
  const [o, setO] = useState<Opts>({ ...DEFAULTS, ...saved });
  const [inside, setInside] = useState(false);
  const [plan, setPlan] = useState<PlanItem[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [last, setLast] = useState<Outcome | null>(null);
  const set = <K extends keyof Opts>(k: K, v: Opts[K]) => setO((x) => ({ ...x, [k]: v }));

  // Live preview, a moment after typing stops.
  useEffect(() => {
    if (!paths.length) return setPlan([]);
    let live = true;
    const t = window.setTimeout(() => {
      ft<PlanItem[]>("bulk-rename", "preview", { paths, opts: o, into_folders: inside })
        .then((p) => {
          if (!live) return;
          setPlan(p);
          setErr(null);
        })
        .catch((e) => {
          if (live) setErr(errText(e));
        });
    }, 180);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [paths, o, inside]);

  const changing = plan.filter((p) => p.changed && !p.problem).length;
  const blocked = plan.filter((p) => p.problem).length;
  const shown = useMemo(() => plan.slice(0, 400), [plan]);

  const apply = async () => {
    setBusy(true);
    try {
      const out = await ft<Outcome>("bulk-rename", "apply", { paths, opts: o, into_folders: inside });
      setLast(out);
      void setSaved(o);
      // The list now holds the new names (folders stay as they were).
      if (!inside) {
        const moved = new Map(out.renamed.map((d) => [d.from, d.to]));
        setPaths((ps) => ps.map((p) => moved.get(p) ?? p));
      } else setPaths((ps) => [...ps]);
      flash(`Renamed ${out.renamed.length} ${out.renamed.length === 1 ? "file" : "files"}`, out.failed.length ? `${out.failed.length} couldn't be renamed` : undefined);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const undo = async () => {
    if (!last) return;
    setBusy(true);
    try {
      const out = await ft<Outcome>("bulk-rename", "undo", { done: last.renamed });
      if (!inside) {
        const back = new Map(out.renamed.map((d) => [d.from, d.to]));
        setPaths((ps) => ps.map((p) => back.get(p) ?? p));
      } else setPaths((ps) => [...ps]);
      setLast(null);
      flash(`Put back ${out.renamed.length} names`, out.failed.length ? `${out.failed.length} couldn't be put back` : undefined);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="ft ft-rename">
      <PathPicker paths={paths} onChange={setPaths} />
      <div className="ft-grid2">
        <input className="field" placeholder={o.regex ? "Find (regular expression)" : "Find"} value={o.find} onChange={(e) => set("find", e.target.value)} aria-label="Find" spellCheck={false} />
        <input className="field" placeholder="Replace with ({n} = number)" value={o.replace} onChange={(e) => set("replace", e.target.value)} aria-label="Replace with" spellCheck={false} />
      </div>
      <div className="row wrap ft-opts">
        <Toggle on={o.regex} set={(v) => set("regex", v)} label="Regex" />
        <Toggle on={o.match_case} set={(v) => set("match_case", v)} label="Match case" />
        <Toggle on={o.all} set={(v) => set("all", v)} label="Every match" />
        <Toggle on={inside} set={setInside} label="Files inside folders" />
      </div>
      <div className="row wrap ft-opts">
        <Seg label="Apply to" value={o.scope} onChange={(v) => set("scope", v)} options={[{ value: "name", label: "Name" }, { value: "ext", label: "Extension" }, { value: "both", label: "Both" }]} />
        <Seg
          label="Case"
          value={o.case}
          onChange={(v) => set("case", v)}
          options={[{ value: "", label: "Keep" }, { value: "lower", label: "lower" }, { value: "upper", label: "UPPER" }, { value: "title", label: "Title" }, { value: "sentence", label: "Sentence" }]}
        />
        <Toggle on={o.number} set={(v) => set("number", v)} label="Number" />
        {(o.number || o.replace.includes("{n}")) && (
          <>
            <input className="field ft-num" type="number" min={0} value={o.number_start} onChange={(e) => set("number_start", Math.max(0, +e.target.value || 0))} aria-label="Start at" title="Start at" />
            <input className="field ft-num" type="number" min={1} max={8} value={o.number_pad} onChange={(e) => set("number_pad", Math.min(8, Math.max(1, +e.target.value || 1)))} aria-label="Digits" title="Digits" />
          </>
        )}
      </div>
      {err && <Notice>{err}</Notice>}
      {last && last.failed.length > 0 && (
        <Notice>
          {last.failed.slice(0, 3).map(([p, why]) => `${p.split(/[\\/]/).pop()}: ${why}`).join(" · ")}
          {last.failed.length > 3 ? ` · and ${last.failed.length - 3} more` : ""}
        </Notice>
      )}
      {paths.length === 0 ? (
        <div className="dropzone">
          <Replace width={26} height={26} />
          <p>Add files or a folder, then type what to find and what to put instead.</p>
          <p className="faint">You see every new name before anything changes, and you can undo it.</p>
        </div>
      ) : (
        <ul className="list ft-scroll ft-rename-list">
          {shown.map((p) => (
            <li key={p.from} className={`ft-rename-row ${p.problem ? "bad" : p.changed ? "on" : ""}`} title={p.problem ?? p.from}>
              <span className="truncate">{p.name_from}</span>
              <ArrowRight width={13} className="faint" />
              <span className="truncate">{p.problem ? p.problem : p.name_to}</span>
            </li>
          ))}
          {plan.length > shown.length && <li className="faint">…and {plan.length - shown.length} more</li>}
        </ul>
      )}
      <div className="row">
        <span className="faint grow">
          {plan.length ? `${changing} of ${plan.length} will change${blocked ? `, ${blocked} can't` : ""}` : ""}
        </span>
        {last && last.renamed.length > 0 && (
          <button className="btn sm ghost" onClick={undo} disabled={busy}>
            <Undo2 /> Undo
          </button>
        )}
        <button className="btn sm primary" onClick={apply} disabled={busy || changing === 0}>
          {busy ? <Spinner size={14} /> : <Replace />} Rename {changing || ""}
        </button>
      </div>
    </div>
  );
}

export const tool: ToolDef = {
  id: "bulk-rename",
  name: "Bulk rename",
  blurb: "Rename many files at once with find and replace.",
  icon: Replace,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["rename multiple files", "power rename", "rename files", "regex", "batch rename", "number files"],
  Comp: BulkRename,
};
