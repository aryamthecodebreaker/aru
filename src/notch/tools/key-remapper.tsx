import { ArrowRight, Keyboard, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { useJsonSetting, useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";
import { ComboPicker } from "./wk/ComboPicker";
import { comboName, isPlain, ruleProblem, type Combo, type Rule } from "./wk/keys";

const K = "tool.key-remapper.";

const IDEAS: { label: string; rule: Rule }[] = [
  { label: "Caps Lock as Esc", rule: { from: { key: "CapsLock" }, to: { key: "Escape" }, app: "", on: true } },
  { label: "Caps Lock as Ctrl", rule: { from: { key: "CapsLock" }, to: { key: "ControlLeft" }, app: "", on: true } },
  { label: "Insert off", rule: { from: { key: "Insert" }, to: { key: "Disabled" }, app: "", on: true } },
];

function KeyRemapper({ flash }: ToolCtx) {
  const { s, set } = useSettings();
  const [rules, setRules] = useJsonSetting<Rule[]>(`${K}rules`, []);
  const on = s[`${K}on`] !== "0";
  const blank: Rule = { from: { key: "" }, to: { key: "" }, app: "", on: true };
  const [draft, setDraft] = useState<Rule>(blank);
  const [editing, setEditing] = useState<number | null>(null);
  const [apps, setApps] = useState<string[]>([]);

  useEffect(() => {
    if (!IS_MAC) void api.tool<string[]>("key-remapper", "apps").then(setApps).catch(() => {});
  }, []);

  const apply = () => api.tool("key-remapper", "apply").catch((e) => flash(errText(e)));
  const save = async (next: Rule[]) => {
    try {
      await setRules(next);
      await apply();
    } catch (e) {
      flash(errText(e));
    }
  };
  const remove = (index: number) => {
    if (editing === index) {
      setDraft(blank);
      setEditing(null);
    } else if (editing != null && index < editing) {
      setEditing(editing - 1);
    }
    void save(rules.filter((_, i) => i !== index));
  };
  const problem = draft.from.key || draft.to.key ? ruleProblem(draft, rules, editing, IS_MAC) : null;
  const add = () => {
    if (problem || !draft.from.key || !draft.to.key) return;
    const r = { ...draft, app: draft.app.trim().toLowerCase() };
    void save(editing == null ? [...rules, r] : rules.map((x, i) => (i === editing ? r : x)));
    setDraft(blank);
    setEditing(null);
  };

  return (
    <div className="kr">
      <div className="row">
        <Switch on={on} onChange={(v) => void set(`${K}on`, v ? "1" : "0").then(apply).catch((e) => flash(errText(e)))} label="Remaps on" />
        <span className="muted grow">{on ? "Remaps are on" : "Remaps are paused"}</span>
        {rules.length === 0 &&
          IDEAS.map((i) => (
            <button key={i.label} className="btn ghost sm" onClick={() => void save([...rules, i.rule])}>
              <Plus /> {i.label}
            </button>
          ))}
      </div>
      <div className="kr-form">
        <ComboPicker label="Change" value={draft.from} onChange={(c: Combo) => setDraft({ ...draft, from: c })} keysOnly={IS_MAC} />
        <ArrowRight className="kr-arrow" aria-hidden />
        <ComboPicker label="Into" value={draft.to} onChange={(c: Combo) => setDraft({ ...draft, to: c })} allowOff keysOnly={IS_MAC} />
        {!IS_MAC && (
          <select className="field kr-app" value={draft.app} onChange={(e) => setDraft({ ...draft, app: e.target.value })} aria-label="Where">
            <option value="">In every app</option>
            {[...new Set([...apps, ...(draft.app ? [draft.app] : [])])].map((a) => (
              <option key={a} value={a}>
                Only in {a}
              </option>
            ))}
          </select>
        )}
        <button className="btn primary sm" onClick={add} disabled={!!problem || !draft.from.key || !draft.to.key}>
          {editing == null ? (<><Plus /> Add</>) : "Save"}
        </button>
        {editing != null && (
          <button className="btn ghost sm" onClick={() => (setDraft(blank), setEditing(null))}>
            Cancel
          </button>
        )}
      </div>
      {problem && <p className="err">{problem}</p>}
      <ul className="kr-list">
        {rules.length === 0 && <li className="muted">No remaps yet. Pick a key on the left and what it should become on the right.</li>}
        {rules.map((r, i) => (
          <li key={i} className={`kr-rule ${r.on ? "" : "off"}`}>
            <Switch on={r.on} onChange={(v) => void save(rules.map((x, j) => (j === i ? { ...x, on: v } : x)))} label={`Use ${comboName(r.from, IS_MAC)}`} />
            <button className="kr-rule-body" onClick={() => (setDraft(r), setEditing(i))} title="Edit">
              <kbd>{comboName(r.from, IS_MAC)}</kbd>
              <ArrowRight aria-hidden />
              <kbd>{r.to.key === "Disabled" ? "nothing" : comboName(r.to, IS_MAC)}</kbd>
              <span className="faint">{r.app ? `only in ${r.app}` : "everywhere"}</span>
              {isPlain(r.from) && !isPlain(r.to) && <span className="faint">(held keys hold the shortcut)</span>}
            </button>
            <button className="icon-btn" aria-label={`Delete ${comboName(r.from, IS_MAC)}`} onClick={() => remove(i)}>
              <Trash2 />
            </button>
          </li>
        ))}
      </ul>
      <p className="faint">
        <Keyboard width={12} />{" "}
        {IS_MAC
          ? "On a Mac, single keys are remapped in the keyboard driver: no permission needed, and they apply everywhere."
          : "Remaps work in every app except ones running as administrator. Aru's own windows are remapped too, so you can try a remap right here."}
      </p>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "key-remapper",
  name: "Key remapper",
  blurb: "Remap keys and make your own shortcuts.",
  icon: Keyboard,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["swap keys", "keyboard manager", "remap", "shortcut", "caps lock", "rebind"],
  Comp: KeyRemapper,
};
