import { plural } from "../../lib/format";
import { ArrowRight, Replace, Undo2, X } from "../../ui/icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { Notice, Seg, Spinner, Switch } from "../../ui/controls";
import { useJsonSetting } from "../../lib/hooks";
import { createSession } from "../../lib/store";
import { changedPart } from "./files/names";
import { errText, ft, PathPicker, PickArea } from "./files/shared";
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

const usePaths = createSession<string[]>([]);
/** What's typed now; null until something changes, so the last used options show. */
const useOpts = createSession<Opts | null>(null);
const useLast = createSession<Outcome | null>(null);

/** The new name with the part that differs from the old one lit. */
function NewName({ from, to }: { from: string; to: string }) {
  const [a, b] = changedPart(from, to);
  return (
    <span className="truncate" title={to}>
      {to.slice(0, a)}
      <mark>{to.slice(a, b)}</mark>
      {to.slice(b)}
    </span>
  );
}

function Toggle({ on, set, label }: { on: boolean; set: (v: boolean) => void; label: string }) {
  return (
    <label className="row ft-toggle">
      <Switch on={on} onChange={set} label={label} />
      <span>{label}</span>
    </label>
  );
}

function BulkRename({ flash }: ToolCtx) {
  const [paths, setPaths] = usePaths();
  const [saved, setSaved] = useJsonSetting<Opts>("tool.bulk-rename.opts", DEFAULTS);
  const [typed, setTyped] = useOpts();
  // Same object until something changes: the preview below depends on it.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const o = useMemo<Opts>(() => ({ ...DEFAULTS, ...saved, ...typed }), [JSON.stringify(saved), typed]);
  const [inside, setInside] = useState(false);
  const [plan, setPlan] = useState<PlanItem[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [last, setLast] = useLast();
  const find = useRef<HTMLInputElement>(null);
  const set = <K extends keyof Opts>(k: K, v: Opts[K]) => setTyped({ ...o, [k]: v });
  // Files in: the next thing is what to find.
  const some = paths.length > 0;
  useEffect(() => {
    if (some) find.current?.focus();
  }, [some]);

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
      flash(`Put back ${plural(out.renamed.length, "name")}`, out.failed.length ? `${out.failed.length} couldn't be put back` : undefined);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="ft ft-rename">
      <PathPicker paths={paths} onChange={setPaths}>
        {last && last.renamed.length > 0 && (
          <button className="btn sm ghost" onClick={undo} disabled={busy} title={`Put back ${last.renamed.length} old names`}>
            <Undo2 /> Undo
          </button>
        )}
        <button className="btn sm primary" onClick={apply} disabled={busy || changing === 0}>
          {busy ? <Spinner size={14} /> : <Replace />} Rename {changing || ""}
        </button>
      </PathPicker>
      <div className="ft-grid2">
        <input ref={find} className="field" placeholder={o.regex ? "Find (regular expression)" : "Find"} value={o.find} onChange={(e) => set("find", e.target.value)} aria-label="Find" spellCheck={false} />
        <input className="field" placeholder="Replace with ({n} = number)" value={o.replace} onChange={(e) => set("replace", e.target.value)} aria-label="Replace with" spellCheck={false} />
      </div>
      <div className="row wrap ft-opts">
        <Toggle on={o.regex} set={(v) => set("regex", v)} label="Regex" />
        <Toggle on={o.match_case} set={(v) => set("match_case", v)} label="Match case" />
        <Toggle on={o.all} set={(v) => set("all", v)} label="Every match" />
        <Toggle on={inside} set={setInside} label="Files inside folders" />
        <span className="grow" />
        {plan.length > 0 && (
          <span className={blocked ? "err" : "faint"} role="status">
            {changing} of {plan.length} will change{blocked ? `, ${blocked} can't` : ""}
          </span>
        )}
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
        <PickArea icon={Replace} paths={paths} onChange={setPaths} title="Click to pick files, or drop them on the notch." hint="You see every new name before anything changes, and you can undo it." />
      ) : (
        <ul className="list ft-scroll ft-rename-list">
          {shown.map((p) => (
            <li key={p.from} className={`ft-rename-row ${p.problem ? "bad" : p.changed ? "on" : ""}`} title={p.problem ?? p.from}>
              <span className="truncate">{p.name_from}</span>
              <ArrowRight width={13} className="faint" />
              {p.problem ? <span className="truncate">{p.problem}</span> : <NewName from={p.name_from} to={p.name_to} />}
              {!inside && (
                <button className="icon-btn" aria-label={`Leave out ${p.name_from}`} title="Leave this one out" onClick={() => setPaths(paths.filter((x) => x !== p.from))}>
                  <X />
                </button>
              )}
            </li>
          ))}
          {plan.length > shown.length && <li className="faint">…and {plan.length - shown.length} more</li>}
        </ul>
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "bulk-rename",
  name: "Bulk rename",
  blurb: "Rename many files in one go.",
  icon: Replace,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  takesFiles: true,
  words: ["rename multiple files", "power rename", "rename files", "regex", "batch rename", "number files"],
  Comp: BulkRename,
};
