// A key-or-shortcut picker: press it, or pick it from the modifiers and the key list.
import { Keyboard } from "../../../ui/icons";
import { useState } from "react";
import { IS_MAC } from "../../../lib/platform";
import { comboFromEvent, comboName, DISABLED, keyCodes, keyName, type Combo } from "./keys";

export function ComboPicker({ value, onChange, label, allowOff, keysOnly }: { value: Combo; onChange: (c: Combo) => void; label: string; allowOff?: boolean; keysOnly?: boolean }) {
  const [listening, setListening] = useState(false);
  const mods: [keyof Combo, string][] = IS_MAC
    ? [["ctrl", "⌃"], ["alt", "⌥"], ["shift", "⇧"], ["win", "⌘"]]
    : [["ctrl", "Ctrl"], ["alt", "Alt"], ["shift", "Shift"], ["win", "Win"]];
  const off = value.key === DISABLED;
  return (
    <div className="kr-pick" role="group" aria-label={label}>
      <button
        type="button"
        className={`btn sm kr-press ${listening ? "listening" : ""}`}
        title="Click, then press the key or shortcut"
        onClick={() => setListening(true)}
        onBlur={() => setListening(false)}
        onKeyDown={(e) => {
          if (!listening) return;
          e.preventDefault();
          e.stopPropagation();
          const c = comboFromEvent(e);
          if (!c) return;
          // Wait for a real key when only modifiers are down.
          if (/^(Control|Shift|Alt|Meta)/.test(c.key) && (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) && !keysOnly) return;
          onChange(keysOnly ? { key: c.key } : c);
          setListening(false);
        }}
      >
        <Keyboard /> {listening ? "Press it now…" : value.key ? <kbd>{off ? "nothing" : comboName(value, IS_MAC)}</kbd> : "Press a key"}
      </button>
      {!keysOnly &&
        mods.map(([m, name]) => (
          <button
            key={m}
            type="button"
            className={`kr-mod ${value[m] ? "on" : ""}`}
            aria-pressed={!!value[m]}
            disabled={off}
            onClick={() => onChange({ ...value, [m]: !value[m] || undefined })}
          >
            {name}
          </button>
        ))}
      <select className="field" value={value.key} onChange={(e) => onChange(e.target.value === DISABLED ? { key: DISABLED } : { ...value, key: e.target.value })} aria-label={`${label} key`}>
        <option value="">Key…</option>
        {allowOff && <option value={DISABLED}>Nothing (turn the key off)</option>}
        {keyCodes(IS_MAC).map((c) => (
          <option key={c} value={c}>
            {keyName(c, IS_MAC)}
          </option>
        ))}
      </select>
    </div>
  );
}
