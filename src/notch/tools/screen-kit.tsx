// Shared bits for the screen and mouse tools' screens (ruler, mouse
// helpers, window crop, zoom and draw, drag windows, accent picker).
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../../lib/api";
import { useEvent, useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";

export type KeyStatus = { key: string; default: string; active: boolean; setting: string };

/** A tool's `status` action, refreshed when its settings change. */
export function useStatus<T>(tool: string) {
  const [data, setData] = useState<T | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const live = useRef(true);
  const seq = useRef(0);
  const refresh = useRef<number | undefined>(undefined);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      window.clearTimeout(refresh.current);
    };
  }, []);
  const load = () => {
    const run = ++seq.current;
    void api.tool<T>(tool, "status").then(
      (d) => {
        if (live.current && run === seq.current) setData(d);
      },
      (e) => {
        if (live.current && run === seq.current) setErr(errText(e));
      }
    );
  };
  useEffect(() => void load(), [tool]);
  // Shortcuts re-register a moment after the setting changes.
  useEvent<[string, string]>("settings:changed", ([k]) => {
    if (!k.startsWith("tool.")) return;
    window.clearTimeout(refresh.current);
    refresh.current = window.setTimeout(() => void load(), 400);
  });
  return { data, err, reload: load };
}

/** "win+alt+l" -> "Win + Alt + L" (Windows) or "⌃⌥L" (Mac). */
export function prettyKey(k: string): string {
  if (!k || k === "off") return "Off";
  const parts = k.split("+").map((p) => p.trim().toLowerCase());
  if (IS_MAC) {
    const sym: Record<string, string> = { ctrl: "⌃", control: "⌃", alt: "⌥", option: "⌥", shift: "⇧", win: "⌘", cmd: "⌘", super: "⌘" };
    return parts.map((p) => sym[p] ?? p.toUpperCase()).join("");
  }
  const name: Record<string, string> = { ctrl: "Ctrl", control: "Ctrl", alt: "Alt", shift: "Shift", win: "Win", super: "Win" };
  return parts.map((p) => name[p] ?? p.toUpperCase()).join(" + ");
}

/** Turn a key press into a shortcut string, or null if it isn't one. */
export function shortcutFromEvent(e: { key: string; code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): string | null {
  const m = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code);
  if (!m) return null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.metaKey && "win"].filter(Boolean) as string[];
  if (!mods.some((x) => x !== "shift")) return null;
  return [...mods, (m[1] ?? m[2]).toLowerCase()].join("+");
}

/** One global shortcut: shows it, records a new one, turns it off. */
export function ShortcutRow({ label, status }: { label: string; status: KeyStatus | undefined }) {
  const { set } = useSettings();
  const [recording, setRecording] = useState(false);
  if (!status) return null;
  const off = status.key === "off";
  return (
    <div className="row sk-row">
      <span className="grow">{label}</span>
      {recording ? (
        <button
          className="btn sm sk-rec"
          autoFocus
          onKeyDown={(e) => {
            e.preventDefault();
            if (e.key === "Escape") return setRecording(false);
            const k = shortcutFromEvent(e);
            if (k) {
              void set(status.setting, k);
              setRecording(false);
            }
          }}
          onBlur={() => setRecording(false)}
        >
          Press the new keys…
        </button>
      ) : (
        <button className="btn ghost sm sk-key" onClick={() => setRecording(true)} title="Change shortcut">
          <kbd>{prettyKey(status.key)}</kbd>
        </button>
      )}
      {!off && !status.active && <span className="tool-chip warn">Taken by another app</span>}
      {off ? (
        <button className="btn ghost sm" onClick={() => void set(status.setting, status.default)}>
          Turn on
        </button>
      ) : (
        <button className="btn ghost sm" onClick={() => void set(status.setting, "off")}>
          Turn off
        </button>
      )}
    </div>
  );
}

/** An on/off setting with a line of explanation. */
export function ToggleRow({ setting, label, children, fallback = false }: { setting: string; label: string; children?: ReactNode; fallback?: boolean }) {
  const { s, set } = useSettings();
  const v = s[setting];
  const isOn = v == null || v === "" ? fallback : v === "1";
  return (
    <label className="row sk-row sk-toggle">
      <Switch on={isOn} onChange={(x) => void set(setting, x ? "1" : "0")} label={label} />
      <span className="grow">
        <b>{label}</b>
        {children && <span className="muted sk-sub">{children}</span>}
      </span>
    </label>
  );
}

/** Run an action and show its error, if any, in the tool screen. */
export async function act(tool: string, action: string, flash: (t: string, b?: string) => void, args?: unknown) {
  try {
    return await api.tool(tool, action, args);
  } catch (e) {
    flash("Couldn't do that", errText(e));
    return null;
  }
}
