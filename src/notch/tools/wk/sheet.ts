import type { LinuxCan, Os } from "../../../lib/platform";
import { comboName, type Rule } from "./keys";

// Shortcut cheat sheet data: [keys, what it does]. Keys use "+" between them.
export type Group = { title: string; items: [string, string][] };

export const WINDOWS: Group[] = [
  {
    title: "Everyday",
    items: [
      ["Ctrl + C / X / V", "Copy / cut / paste"],
      ["Win + V", "Clipboard history"],
      ["Ctrl + Z / Y", "Undo / redo"],
      ["Ctrl + A", "Select all"],
      ["Ctrl + F", "Find"],
      ["Ctrl + S", "Save"],
      ["Ctrl + P", "Print"],
      ["Ctrl + Shift + Esc", "Task Manager"],
      ["Win + L", "Lock the PC"],
      ["Win + .", "Emoji and symbols"],
    ],
  },
  {
    title: "Windows and desktops",
    items: [
      ["Alt + Tab", "Switch apps"],
      ["Win + Tab", "Task view"],
      ["Win + D", "Show the desktop"],
      ["Win + ← / →", "Snap to a half"],
      ["Win + ↑ / ↓", "Maximise / restore"],
      ["Win + Z", "Snap layouts"],
      ["Win + Shift + ← / →", "Move to the other screen"],
      ["Win + Ctrl + D", "New desktop"],
      ["Win + Ctrl + ← / →", "Switch desktop"],
      ["Alt + F4", "Close the window"],
    ],
  },
  {
    title: "System",
    items: [
      ["Win", "Start"],
      ["Win + E", "File Explorer"],
      ["Win + I", "Settings"],
      ["Win + A", "Quick settings"],
      ["Win + N", "Notifications and calendar"],
      ["Win + S", "Search"],
      ["Win + R", "Run"],
      ["Win + X", "Power user menu"],
      ["Win + Shift + S", "Screenshot a part"],
      ["PrtScn", "Screenshot tool"],
      ["Win + Alt + R", "Record the game / app"],
      ["Win + H", "Voice typing"],
    ],
  },
  {
    title: "Text",
    items: [
      ["Ctrl + ← / →", "Jump a word"],
      ["Ctrl + Backspace", "Delete a word"],
      ["Shift + arrows", "Select"],
      ["Home / End", "Start / end of line"],
      ["Ctrl + Home / End", "Top / bottom"],
    ],
  },
];

export const MAC: Group[] = [
  {
    title: "Everyday",
    items: [
      ["⌘ + C / X / V", "Copy / cut / paste"],
      ["⌘ + Z / ⇧⌘Z", "Undo / redo"],
      ["⌘ + A", "Select all"],
      ["⌘ + F", "Find"],
      ["⌘ + S", "Save"],
      ["⌘ + Space", "Spotlight"],
      ["⌃ + ⌘ + Space", "Emoji and symbols"],
      ["⌃ + ⌘ + Q", "Lock the Mac"],
      ["⌥ + ⌘ + Esc", "Force quit"],
    ],
  },
  {
    title: "Windows and apps",
    items: [
      ["⌘ + Tab", "Switch apps"],
      ["⌘ + `", "Next window of this app"],
      ["⌘ + W", "Close the window"],
      ["⌘ + Q", "Quit the app"],
      ["⌘ + M", "Minimise"],
      ["⌘ + H", "Hide the app"],
      ["⌃ + ↑", "Mission Control"],
      ["⌃ + ← / →", "Switch space"],
      ["⌃ + ⌘ + F", "Full screen"],
    ],
  },
  {
    title: "Screenshots",
    items: [
      ["⇧ + ⌘ + 3", "Whole screen"],
      ["⇧ + ⌘ + 4", "Part of the screen"],
      ["⇧ + ⌘ + 5", "Screenshot and record"],
    ],
  },
  {
    title: "Text",
    items: [
      ["⌥ + ← / →", "Jump a word"],
      ["⌘ + ← / →", "Start / end of line"],
      ["⌥ + Delete", "Delete a word"],
      ["⌘ + ↑ / ↓", "Top / bottom"],
    ],
  },
];

type Items = Group["items"];

/** Linux: what nearly every app shares, and the desktop's own keys as it
 *  comes. A window manager you set up yourself has only yours. */
const DESKTOPS: { match: RegExp; name: string; items: Items }[] = [
  {
    match: /gnome|ubuntu/,
    name: "GNOME",
    items: [
      ["Super", "Overview and search"],
      ["Super + A", "All apps"],
      ["Super + ← / →", "Snap to a half"],
      ["Super + ↑ / ↓", "Maximise / restore"],
      ["Super + Shift + ← / →", "Move to the other screen"],
      ["Super + PgUp / PgDn", "Switch workspace"],
      ["Super + V", "Notifications and calendar"],
      ["Super + L", "Lock the screen"],
      ["Alt + Tab", "Switch apps"],
      ["Alt + `", "Next window of this app"],
      ["Alt + F2", "Run a command"],
      ["Alt + F4", "Close the window"],
      ["PrtScn", "Screenshot and record"],
    ],
  },
  {
    match: /kde|plasma/,
    name: "KDE Plasma",
    items: [
      ["Super", "App launcher"],
      ["Alt + Space", "Search and run (KRunner)"],
      ["Super + W", "Overview"],
      ["Super + arrows", "Snap to a half"],
      ["Super + PgUp", "Maximise"],
      ["Super + D", "Show the desktop"],
      ["Super + E", "Files"],
      ["Super + V", "Clipboard history"],
      ["Super + .", "Emoji and symbols"],
      ["Super + L", "Lock the screen"],
      ["Alt + Tab", "Switch windows"],
      ["Alt + `", "Next window of this app"],
      ["Alt + F4", "Close the window"],
      ["PrtScn", "Screenshot (Spectacle)"],
    ],
  },
  {
    match: /xfce|cinnamon|mate/,
    name: "Desktop",
    items: [
      ["Alt + Tab", "Switch windows"],
      ["Ctrl + Alt + ← / →", "Switch workspace"],
      ["Ctrl + Alt + L", "Lock the screen"],
      ["Alt + F2", "Run a command"],
      ["Alt + F4", "Close the window"],
      ["PrtScn", "Screenshot"],
    ],
  },
];

export function linuxGroups(desktop: string): Group[] {
  const d = DESKTOPS.find((x) => x.match.test(desktop.toLowerCase()));
  return [
    {
      title: "Everyday",
      items: [
        ["Ctrl + C / X / V", "Copy / cut / paste"],
        ["Middle click", "Paste what you last selected"],
        ["Ctrl + Z", "Undo"],
        ["Ctrl + Shift + Z", "Redo"],
        ["Ctrl + A", "Select all"],
        ["Ctrl + F", "Find"],
        ["Ctrl + S", "Save"],
        ["Ctrl + P", "Print"],
        ["Ctrl + Q", "Quit the app"],
      ],
    },
    ...(d ? [{ title: d.name, items: d.items }] : []),
    WINDOWS[3],
  ];
}

/** Per app, matched by program name or Mac app name (lowercase). `linux` is
 *  for where it differs from Windows. */
export const APPS: { match: string[]; name: string; win: Items; mac: Items; linux?: Items }[] = [
  {
    match: ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "arc.exe", "google chrome", "safari", "firefox", "microsoft edge", "arc", "brave browser", "chrome", "chromium", "brave", "msedge", "vivaldi-bin", "firefox-bin", "firefox-esr", "librewolf", "zen", "epiphany"],
    name: "Browser",
    win: [["Ctrl + T", "New tab"], ["Ctrl + Shift + T", "Reopen closed tab"], ["Ctrl + W", "Close tab"], ["Ctrl + Tab", "Next tab"], ["Ctrl + L", "Address bar"], ["Ctrl + Shift + N", "Private window"], ["Ctrl + 1…9", "Go to tab"], ["F5", "Reload"]],
    mac: [["⌘ + T", "New tab"], ["⇧ + ⌘ + T", "Reopen closed tab"], ["⌘ + W", "Close tab"], ["⌃ + Tab", "Next tab"], ["⌘ + L", "Address bar"], ["⇧ + ⌘ + N", "Private window"], ["⌘ + 1…9", "Go to tab"], ["⌘ + R", "Reload"]],
  },
  {
    match: ["code.exe", "cursor.exe", "code", "cursor", "visual studio code", "codium", "code-oss"],
    name: "Code editor",
    win: [["Ctrl + P", "Go to file"], ["Ctrl + Shift + P", "Commands"], ["Ctrl + /", "Comment line"], ["Alt + ↑ / ↓", "Move line"], ["Ctrl + D", "Select next match"], ["Ctrl + `", "Terminal"], ["F12", "Go to definition"], ["Ctrl + B", "Side bar"]],
    mac: [["⌘ + P", "Go to file"], ["⇧ + ⌘ + P", "Commands"], ["⌘ + /", "Comment line"], ["⌥ + ↑ / ↓", "Move line"], ["⌘ + D", "Select next match"], ["⌃ + `", "Terminal"], ["F12", "Go to definition"], ["⌘ + B", "Side bar"]],
  },
  {
    match: ["explorer.exe", "finder", "nautilus", "dolphin", "thunar", "nemo", "caja", "pcmanfm", "pcmanfm-qt"],
    name: "Files",
    win: [["Ctrl + N", "New window"], ["Ctrl + Shift + N", "New folder"], ["F2", "Rename"], ["Alt + ↑", "Up a folder"], ["Alt + Enter", "Properties"], ["Ctrl + L", "Address bar"], ["Shift + Delete", "Delete for good"]],
    mac: [["⌘ + N", "New window"], ["⇧ + ⌘ + N", "New folder"], ["Enter", "Rename"], ["⌘ + ↑", "Up a folder"], ["⌘ + I", "Get info"], ["⇧ + ⌘ + G", "Go to folder"], ["Space", "Quick Look"]],
  },
  {
    match: ["winword.exe", "excel.exe", "powerpnt.exe", "microsoft word", "microsoft excel", "microsoft powerpoint", "pages", "numbers", "keynote", "soffice.bin"],
    name: "Office",
    win: [["Ctrl + B / I / U", "Bold / italic / underline"], ["Ctrl + K", "Link"], ["F7", "Spelling"], ["Ctrl + Enter", "Page break (Word)"], ["F2", "Edit cell (Excel)"], ["Ctrl + ;", "Today's date (Excel)"], ["F5", "Start slideshow (PowerPoint)"]],
    linux: [["Ctrl + B / I / U", "Bold / italic / underline"], ["Ctrl + K", "Link"], ["F7", "Spelling"], ["Ctrl + Enter", "Page break (Writer)"], ["F2", "Edit cell (Calc)"], ["Ctrl + ;", "Today's date (Calc)"], ["F5", "Start slideshow (Impress)"]],
    mac: [["⌘ + B / I / U", "Bold / italic / underline"], ["⌘ + K", "Link"], ["⌥ + ⌘ + L", "Spelling"], ["⌃ + ;", "Today's date (Excel)"], ["⇧ + ⌘ + Enter", "Start slideshow"]],
  },
  {
    match: ["slack.exe", "discord.exe", "ms-teams.exe", "slack", "discord", "microsoft teams"],
    name: "Chat",
    win: [["Ctrl + K", "Jump to a chat"], ["Alt + ↑ / ↓", "Previous / next chat"], ["Shift + Enter", "New line"], ["↑", "Edit your last message"], ["Ctrl + Shift + M", "Mute (calls)"]],
    mac: [["⌘ + K", "Jump to a chat"], ["⌥ + ↑ / ↓", "Previous / next chat"], ["⇧ + Enter", "New line"], ["↑", "Edit your last message"], ["⇧ + ⌘ + M", "Mute (calls)"]],
  },
  {
    match: ["windowsterminal.exe", "wt.exe", "powershell.exe", "pwsh.exe", "cmd.exe", "terminal", "iterm2", "warp", "ghostty", "gnome-terminal-server", "ptyxis", "kgx", "konsole", "xfce4-terminal", "mate-terminal", "tilix", "terminator", "alacritty", "kitty", "wezterm-gui", "foot", "xterm"],
    name: "Terminal",
    win: [["Ctrl + Shift + T", "New tab"], ["Ctrl + Shift + W", "Close tab"], ["Alt + Shift + D", "Split pane"], ["Ctrl + C", "Stop the command"], ["Ctrl + R", "Search history (PowerShell)"], ["Tab", "Complete"]],
    linux: [["Ctrl + Shift + C / V", "Copy / paste"], ["Ctrl + C", "Stop the command"], ["Ctrl + R", "Search history"], ["Tab", "Complete"], ["Ctrl + A / E", "Start / end of line"], ["Ctrl + W", "Delete a word"], ["Ctrl + L", "Clear"], ["Ctrl + D", "Close the shell"]],
    mac: [["⌘ + T", "New tab"], ["⌘ + W", "Close tab"], ["⌘ + D", "Split pane (iTerm)"], ["⌃ + C", "Stop the command"], ["⌃ + R", "Search history"], ["⌘ + K", "Clear"]],
  },
];

export function appSheet(app: string | null | undefined, os: "windows" | "mac" | "linux") {
  if (!app) return null;
  const a = app.toLowerCase();
  const hit = APPS.find((x) => x.match.includes(a));
  return hit ? { name: hit.name, items: os === "mac" ? hit.mac : os === "linux" ? (hit.linux ?? hit.win) : hit.win } : null;
}

/** Groups and items that match a search. */
export function filterGroups(groups: Group[], q: string): Group[] {
  const t = q.trim().toLowerCase();
  if (!t) return groups;
  return groups.map((g) => ({ ...g, items: g.items.filter(([k, d]) => k.toLowerCase().includes(t) || d.toLowerCase().includes(t)) })).filter((g) => g.items.length > 0);
}

/** "Ctrl + C / X / V" -> [["Ctrl"], ["C", "X", "V"]]: the keys pressed
 *  together, each with its alternatives. */
export const keycaps = (keys: string): string[][] => keys.split(" + ").map((k) => (k === "/" ? [k] : k.split(" / ")));

export type AruGroupInput = {
  os: Os;
  s: Record<string, string | undefined>;
  rules: Rule[];
  linuxCan?: Pick<LinuxCan, "place" | "windows">;
  commandBar?: string | null;
};

/** The "Aru" section of the shortcut cheat sheet, matching what the tools actually run. */
export function aruGroup({ os, s, rules, linuxCan, commandBar }: AruGroupInput): Group {
  const mac = os === "mac";
  const linux = os === "linux";
  const mod = mac ? "⌃ + ⌥ + ⌘" : linux ? "Ctrl + Alt + Super" : "Ctrl + Alt + Win";
  // On Linux both are off until you turn them on.
  const zoneKeys = linux ? !!linuxCan?.place && s["tool.window-layouts.keys"] === "1" : s["tool.window-layouts.keys"] !== "0";
  const hopKeys = linux ? !!linuxCan?.windows && s["tool.window-hopper.keys"] === "1" : !mac;
  const dragSnap = os === "windows" && s["tool.window-layouts.drag"] !== "0";
  const remapsOn = s["tool.key-remapper.on"] !== "0";
  return {
    title: "Aru",
    items: [
      ...(commandBar ? [[commandBar, "Command bar"] as [string, string]] : []),
      ...(zoneKeys ? ([[`${mod} + 1…9`, "Snap to zone"], [`${mod} + ← / →`, "Next zone"]] as [string, string][]) : []),
      ...(hopKeys ? [["Alt + `", "Next window of this app"] as [string, string]] : []),
      ...(dragSnap ? [["Shift + drag a window", "Drop it in a zone"] as [string, string]] : []),
      ...(remapsOn ? rules.filter((r) => r.on).map((r) => [comboName(r.from, mac), `→ ${r.to.key === "Disabled" ? "off" : comboName(r.to, mac)}${r.app ? ` in ${r.app}` : ""}`] as [string, string]) : []),
    ],
  };
}
