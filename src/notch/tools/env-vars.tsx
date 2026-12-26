import { ArrowDown, ArrowUp, Copy, History, Layers, Plus, Search, Trash2, Undo2, Variable, X } from "../../ui/icons";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../lib/api";
import { useJsonSetting } from "../../lib/hooks";
import { OS } from "../../lib/platform";
import { Notice, Seg, Spinner, Switch } from "../../ui/controls";
import { expandOf, sameName, toggleProfile, type Profile, type Var } from "./env-profiles";
import { repeats } from "./files/names";
import { errText, fmtDate, ft } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/env_vars.rs.

type Vars = { user: Var[]; system: Var[]; supported: boolean };
type Change = { at: number; scope: string; name: string; old: Var | null; new: Var | null };
type Scope = "user" | "system";

const WIN = OS === "windows";
/** What stands between the entries of PATH and lists like it. */
const SEP = WIN ? ";" : ":";
// A colon is common in ordinary values too (https://…), so off Windows only the name tells.
const isList = (name: string, value: string) => /path|dirs$/i.test(name) || (WIN && value.split(SEP).length > 2);

function Editor({ scope, init, taken, onSave, onCancel, onDelete }: { scope: Scope; init: Var | null; taken: string[]; onSave: (old: string | null, v: Var) => Promise<void>; onCancel: () => void; onDelete?: () => void | Promise<void> }) {
  const [name, setName] = useState(init?.name ?? "");
  const [value, setValue] = useState(init?.value ?? "");
  const [asList, setAsList] = useState(init ? isList(init.name, init.value) : false);
  const [busy, setBusy] = useState(false);
  const parts = value.split(SEP);
  const twice = useMemo(() => (asList ? repeats(value.split(SEP), !WIN) : new Set<number>()), [asList, value]);
  const last = useRef<HTMLUListElement>(null);
  const [added, setAdded] = useState(0);
  useEffect(() => {
    if (added) last.current?.querySelector<HTMLInputElement>("li:nth-last-child(2) input")?.focus();
  }, [added]);
  const rename = (n: string) => {
    setName(n);
    // Without the PATH there already is, a terminal finds no commands.
    if (!WIN && !init && n === "PATH" && !value) {
      setValue("$PATH");
      setAsList(true);
    }
  };
  const setPart = (i: number, s: string) => setValue(parts.map((p, j) => (j === i ? s : p)).join(SEP));
  const move = (i: number, d: number) => {
    const p = [...parts];
    const [x] = p.splice(i, 1);
    p.splice(i + d, 0, x);
    setValue(p.join(SEP));
  };
  const clash = name.trim() && taken.some((t) => sameName(t, name.trim()) && !(init && sameName(t, init.name)));
  return (
    <div className="env-edit">
      <div className="row">
        <input className="field grow" placeholder="Name" value={name} onChange={(e) => rename(e.target.value)} aria-label="Name" spellCheck={false} autoFocus={!init} />
        <label className="row ft-toggle">
          <Switch on={asList} onChange={setAsList} label="Edit as a list" />
          <span>List</span>
        </label>
      </div>
      {asList ? (
        <ul className="list env-parts ft-scroll" ref={last}>
          {parts.map((p, i) => (
            <li key={i} className="row">
              <input className="field grow" value={p} onChange={(e) => setPart(i, e.target.value)} aria-label={`Entry ${i + 1}`} spellCheck={false} />
              {twice.has(i) && <span className="reg-chip chg">Repeated</span>}
              <button className="icon-btn" aria-label="Move up" disabled={i === 0} onClick={() => move(i, -1)}>
                <ArrowUp />
              </button>
              <button className="icon-btn" aria-label="Move down" disabled={i === parts.length - 1} onClick={() => move(i, 1)}>
                <ArrowDown />
              </button>
              <button className="icon-btn" aria-label="Remove entry" onClick={() => setValue(parts.filter((_, j) => j !== i).join(SEP))}>
                <X />
              </button>
            </li>
          ))}
          <li className="row">
            <button className="btn sm ghost" onClick={() => (setValue(value ? `${value}${SEP}` : ""), setAdded(added + 1))}>
              <Plus /> Add entry
            </button>
            {twice.size > 0 && (
              <button className="btn sm ghost" onClick={() => setValue(parts.filter((_, i) => !twice.has(i)).join(SEP))}>
                <X /> Remove {twice.size} repeated
              </button>
            )}
          </li>
        </ul>
      ) : (
        <textarea className="field env-value" placeholder="Value" value={value} onChange={(e) => setValue(e.target.value)} aria-label="Value" spellCheck={false} />
      )}
      {clash && <Notice>There's already a variable called {name.trim()}.</Notice>}
      <div className="row">
        {onDelete && (
          <button
            className="btn sm ghost danger"
            disabled={busy}
            onClick={async () => {
              if (busy) return;
              setBusy(true);
              try {
                await onDelete();
              } finally {
                setBusy(false);
              }
            }}
          >
            <Trash2 /> Delete
          </button>
        )}
        <span className="grow faint">{scope === "system" ? "Saving asks Windows for permission." : WIN ? "Apps you open from now on see the change." : "Terminals you open from now on see it."}</span>
        <button className="btn sm ghost" onClick={onCancel}>
          Cancel
        </button>
        <button
          className="btn sm primary"
          disabled={busy || !name.trim() || !!clash}
          onClick={async () => {
            setBusy(true);
            const clean = asList ? value.split(SEP).filter((s) => s.trim()).join(SEP) : value;
            await onSave(init?.name ?? null, { name: name.trim(), value: clean, expand: WIN && expandOf(clean, init?.expand) }).finally(() => setBusy(false));
          }}
        >
          {busy ? <Spinner size={14} /> : null} Save
        </button>
      </div>
    </div>
  );
}

function EnvVars({ flash, fail }: ToolCtx) {
  const [vars, setVars] = useState<Vars | null>(null);
  const [scope, setScope] = useState<Scope>("user");
  const [view, setView] = useState<"vars" | "profiles" | "history">("vars");
  const [q, setQ] = useState("");
  const [editing, setEditing] = useState<Var | "new" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [hist, setHist] = useState<Change[]>([]);
  const [profiles, setProfiles] = useJsonSetting<Profile[]>("tool.env-vars.profiles", []);
  const [draft, setDraft] = useState<{ name: string; text: string } | null>(null);

  const load = useCallback(async () => {
    try {
      setVars(await ft<Vars>("env-vars", "list"));
      setHist(await ft<Change[]>("env-vars", "history"));
    } catch (e) {
      setErr(errText(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const set = async (sc: Scope, old: string | null, v: Var | null) => {
    setErr(null);
    try {
      await ft("env-vars", "set", { scope: sc, old_name: old, var: v });
      await load();
      return true;
    } catch (e) {
      setErr(errText(e));
      return false;
    }
  };

  const list = useMemo(() => {
    const all = vars ? vars[scope] : [];
    const t = q.trim().toLowerCase();
    return all.filter((v) => !t || v.name.toLowerCase().includes(t) || v.value.toLowerCase().includes(t));
  }, [vars, scope, q]);

  const switching = useRef(false);
  const toggle = async (i: number) => {
    if (switching.current) return;
    const p = profiles[i];
    setErr(null);
    switching.current = true;
    try {
      await toggleProfile(profiles, i, {
        list: async () => (await ft<Vars>("env-vars", "list")).user,
        put: async (name, v) => void (await ft("env-vars", "set", { scope: "user", old_name: v ? null : name, var: v })),
        save: setProfiles,
      });
      if (p.on) flash(`${p.name} is off`, "Your variables are back as they were");
      else flash(`${p.name} is on`, `${p.vars.length} variables set`);
    } catch (e) {
      setErr(errText(e));
    } finally {
      // Also after a failure: show what the variables really are now. An error stays up.
      const [v, h] = await Promise.all([ft<Vars>("env-vars", "list"), ft<Change[]>("env-vars", "history")]).catch(() => [null, null] as const);
      if (v) setVars(v);
      if (h) setHist(h);
      switching.current = false;
    }
  };

  if (!vars) return err ? <Notice>{err}</Notice> : <Spinner />;
  if (!vars.supported) return <Notice info>Environment variables can't be edited here.</Notice>;

  return (
    <div className="ft env">
      <div className="row wrap">
        <Seg label="View" value={view} onChange={setView} options={[{ value: "vars", label: "Variables" }, { value: "profiles", label: <span className="ft-seg-ico"><Layers width={13} /> Profiles</span> }, { value: "history", label: <span className="ft-seg-ico"><History width={13} /> Changes</span> }]} />
        {view === "vars" && WIN && (
          <Seg label="Whose" value={scope} onChange={(s) => (setScope(s), setEditing(null))} options={[{ value: "user", label: `Yours ${vars.user.length}` }, { value: "system", label: `System ${vars.system.length}` }]} />
        )}
      </div>
      {err && <Notice>{err}</Notice>}
      {view === "vars" &&
        (editing ? (
          <Editor
            scope={scope}
            init={editing === "new" ? null : editing}
            taken={vars[scope].map((v) => v.name)}
            onCancel={() => setEditing(null)}
            onSave={async (old, v) => {
              if (await set(scope, old, v)) {
                setEditing(null);
                flash(`Saved ${v.name}`);
              }
            }}
            onDelete={
              editing === "new"
                ? undefined
                : async () => {
                    if (await set(scope, (editing as Var).name, null)) {
                      flash(`Deleted ${(editing as Var).name}`, "You can put it back from Changes");
                      setEditing(null);
                    }
                  }
            }
          />
        ) : (
          <>
            <div className="row">
              <div className="search grow">
                <Search width={15} />
                <input className="field" placeholder="Find a variable" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a variable" />
              </div>
              <button className="btn sm" onClick={() => setEditing("new")}>
                <Plus /> New
              </button>
            </div>
            <ul className="list ft-scroll env-list">
              {list.map((v) => (
                <li key={v.name} className="env-li">
                  <button className="env-row" onClick={() => setEditing(v)} title={v.value}>
                    <span className="env-name truncate">{v.name}</span>
                    <span className="faint truncate">{isList(v.name, v.value) ? `${v.value.split(SEP).filter(Boolean).length} entries · ${v.value}` : v.value || "(empty)"}</span>
                  </button>
                  <button className="icon-btn" aria-label={`Copy the value of ${v.name}`} title="Copy value" onClick={() => void api.clipCopy(v.value).then(() => flash(`Copied ${v.name}`), fail)}>
                    <Copy />
                  </button>
                </li>
              ))}
              {list.length === 0 && (
                <li className="faint">
                  {WIN || q ? "Nothing matches." : "Variables you make here work in every terminal you open after. The ones in your own shell files stay there, and Aru doesn't change them. For more folders in PATH, make one called PATH and add them."}
                </li>
              )}
            </ul>
          </>
        ))}
      {view === "profiles" && (
        <>
          <p className="faint">A profile is a set of your variables you switch on together (say, one Java or Node version for a project). Switching it off puts back what was there.</p>
          <ul className="list ft-scroll">
            {profiles.map((p, i) => (
              <li key={p.name} className="row env-profile">
                <Switch on={p.on} onChange={() => void toggle(i)} label={`${p.name} on`} />
                <div className="grow ft-holder-main">
                  <strong className="truncate">{p.name}</strong>
                  <span className="faint truncate">{p.vars.map((v) => `${v.name}=${v.value}`).join("  ·  ")}</span>
                </div>
                <button className="icon-btn" aria-label={`Delete profile ${p.name}`} disabled={p.on} title={p.on ? "Switch it off first" : "Delete profile"} onClick={() => void setProfiles(profiles.filter((_, j) => j !== i))}>
                  <Trash2 />
                </button>
              </li>
            ))}
          </ul>
          {draft ? (
            <div className="env-edit">
              <input className="field" placeholder="Profile name" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} aria-label="Profile name" />
              <textarea className="field env-value" placeholder={`One per line:\nJAVA_HOME=${WIN ? "C:\\Java\\jdk-21" : "~/jdk-21"}\nNODE_ENV=development`} value={draft.text} onChange={(e) => setDraft({ ...draft, text: e.target.value })} aria-label="Variables" spellCheck={false} />
              <div className="row">
                <span className="grow" />
                <button className="btn sm ghost" onClick={() => setDraft(null)}>
                  Cancel
                </button>
                <button
                  className="btn sm primary"
                  disabled={!draft.name.trim() || profiles.some((p) => p.name === draft.name.trim())}
                  onClick={() => {
                    const pv = draft.text
                      .split(/\r?\n/)
                      .map((l) => l.trim())
                      .filter((l) => l.includes("=") && !l.startsWith("="))
                      .map((l) => ({ name: l.slice(0, l.indexOf("=")).trim(), value: l.slice(l.indexOf("=") + 1).trim() }));
                    if (!pv.length) return setErr("Add at least one NAME=value line.");
                    void setProfiles([...profiles, { name: draft.name.trim(), vars: pv, on: false }]);
                    setDraft(null);
                  }}
                >
                  Save profile
                </button>
              </div>
            </div>
          ) : (
            <button className="btn sm" onClick={() => setDraft({ name: "", text: "" })}>
              <Plus /> New profile
            </button>
          )}
        </>
      )}
      {view === "history" && (
        <ul className="list ft-scroll">
          {hist.map((c, i) => (
            <li key={i} className="row env-change">
              <div className="grow ft-holder-main">
                <span className="truncate">
                  <strong>{c.name}</strong> {WIN && <span className="faint">({c.scope === "system" ? "system" : "yours"})</span>} {c.new == null ? "deleted" : c.old == null ? "added" : "changed"}
                </span>
                <span className="faint">{fmtDate(c.at)}</span>
              </div>
              <button
                className="btn sm ghost"
                title={c.old ? `Back to: ${c.old.value}` : "Remove it again"}
                onClick={async () => {
                  if (await set(c.scope as Scope, c.new ? c.new.name : null, c.old)) flash(`Put back ${c.name}`);
                }}
              >
                <Undo2 /> Put back
              </button>
            </li>
          ))}
          {hist.length === 0 && <li className="faint">Changes you make here show up so you can put them back.</li>}
        </ul>
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "env-vars",
  name: "Environment variables",
  blurb: "Edit PATH and friends, with undo.",
  icon: Variable,
  group: "Developer",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["edit path", "env", "path variable", "environment", "java home", "system variables", "export"],
  Comp: EnvVars,
};
