// Features and trackers the user switched off (Settings, Features).
// Everything is on unless its id is in the `features.off` setting. Only the
// user's own switches write it, so restarts and updates keep their choices.
// Rust reads the same key (src-tauri/src/features.rs) to stop trackers.
import { useSettings } from "./hooks";

export const FEATURES_KEY = "features.off";

/** The ids switched off, from the saved setting. Unreadable = none. */
export function offSet(saved: string | undefined): Set<string> {
  try {
    const v: unknown = JSON.parse(saved || "[]");
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
  } catch {
    return new Set();
  }
}

/** The saved value after switching `id` on or off, keeping every other choice. */
export function withSwitch(saved: string | undefined, id: string, on: boolean): string {
  const off = offSet(saved);
  if (on) off.delete(id);
  else off.add(id);
  return JSON.stringify([...off].sort());
}

export const panelId = (id: string) => `panel.${id}`;
export const toolId = (id: string) => `tool.${id}`;

/** Background work that reads something, each with its own switch. `mode`:
 *  the setting behind its On / Pause / Off, which has to agree. */
export const TRACKERS: { id: string; label: string; hint: string; mode?: string }[] = [
  { id: "track.clipboard", label: "Clipboard history", hint: "Keeps what you copy for the Clipboard panel", mode: "clipboard_history" },
  { id: "track.screentime", label: "Screen time", hint: "Counts time in each app", mode: "screentime" },
  { id: "track.media", label: "Now playing", hint: "Reads what's playing for the pill and the player" },
  { id: "track.money", label: "Money from mail", hint: "Reads bank alerts and receipts in your main inbox" },
  { id: "track.ai_usage", label: "AI usage activity", hint: "Indexes Claude Code's local logs for the AI usage view" },
  { id: "track.agents.claude", label: "Claude Code sessions", hint: "Live sessions and Allow on the notch" },
  { id: "track.agents.codex", label: "Codex sessions", hint: "Live sessions and \"Codex finished\" alerts" },
  { id: "track.agents.copilot", label: "Copilot sessions", hint: "Reads Copilot CLI's session logs for the Agents panel" },
  { id: "track.agents.opencode", label: "OpenCode sessions", hint: "Reads OpenCode's local database for the Agents panel" },
  { id: "track.agents.kilo", label: "Kilo sessions", hint: "Reads Kilo Code's local database for the Agents panel" },
  { id: "track.agents.antigravity", label: "Antigravity sessions", hint: "Reads Antigravity's conversation files for the Agents panel" },
  { id: "track.agents.t3code", label: "T3 Code sessions", hint: "Reads T3 Code's own files for the Agents panel and its agents' plan limits" },
  { id: "track.agents.zcode", label: "ZCode sessions", hint: "Reads ZCode's local database for the Agents panel" },
];

/** Switches for every feature, read and written as one saved list. */
export function useFeatures() {
  const { s, set } = useSettings();
  const off = offSet(s[FEATURES_KEY]);
  return {
    on: (id: string) => !off.has(id),
    panelOn: (id: string) => id === "home" || !off.has(panelId(id)),
    toolOn: (id: string) => !off.has(toolId(id)),
    setOn: (id: string, on: boolean) => void set(FEATURES_KEY, withSwitch(s[FEATURES_KEY], id, on)),
    count: off.size,
  };
}
