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

/** Per app, matched by Windows program name or Mac app name (lowercase). */
export const APPS: { match: string[]; name: string; win: [string, string][]; mac: [string, string][] }[] = [
  {
    match: ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "arc.exe", "google chrome", "safari", "firefox", "microsoft edge", "arc", "brave browser"],
    name: "Browser",
    win: [["Ctrl + T", "New tab"], ["Ctrl + Shift + T", "Reopen closed tab"], ["Ctrl + W", "Close tab"], ["Ctrl + Tab", "Next tab"], ["Ctrl + L", "Address bar"], ["Ctrl + Shift + N", "Private window"], ["Ctrl + 1…9", "Go to tab"], ["F5", "Reload"]],
    mac: [["⌘ + T", "New tab"], ["⇧ + ⌘ + T", "Reopen closed tab"], ["⌘ + W", "Close tab"], ["⌃ + Tab", "Next tab"], ["⌘ + L", "Address bar"], ["⇧ + ⌘ + N", "Private window"], ["⌘ + 1…9", "Go to tab"], ["⌘ + R", "Reload"]],
  },
  {
    match: ["code.exe", "cursor.exe", "code", "cursor", "visual studio code"],
    name: "Code editor",
    win: [["Ctrl + P", "Go to file"], ["Ctrl + Shift + P", "Commands"], ["Ctrl + /", "Comment line"], ["Alt + ↑ / ↓", "Move line"], ["Ctrl + D", "Select next match"], ["Ctrl + `", "Terminal"], ["F12", "Go to definition"], ["Ctrl + B", "Side bar"]],
    mac: [["⌘ + P", "Go to file"], ["⇧ + ⌘ + P", "Commands"], ["⌘ + /", "Comment line"], ["⌥ + ↑ / ↓", "Move line"], ["⌘ + D", "Select next match"], ["⌃ + `", "Terminal"], ["F12", "Go to definition"], ["⌘ + B", "Side bar"]],
  },
  {
    match: ["explorer.exe", "finder"],
    name: "Files",
    win: [["Ctrl + N", "New window"], ["Ctrl + Shift + N", "New folder"], ["F2", "Rename"], ["Alt + ↑", "Up a folder"], ["Alt + Enter", "Properties"], ["Ctrl + L", "Address bar"], ["Shift + Delete", "Delete for good"]],
    mac: [["⌘ + N", "New window"], ["⇧ + ⌘ + N", "New folder"], ["Enter", "Rename"], ["⌘ + ↑", "Up a folder"], ["⌘ + I", "Get info"], ["⇧ + ⌘ + G", "Go to folder"], ["Space", "Quick Look"]],
  },
  {
    match: ["winword.exe", "excel.exe", "powerpnt.exe", "microsoft word", "microsoft excel", "microsoft powerpoint", "pages", "numbers", "keynote"],
    name: "Office",
    win: [["Ctrl + B / I / U", "Bold / italic / underline"], ["Ctrl + K", "Link"], ["F7", "Spelling"], ["Ctrl + Enter", "Page break (Word)"], ["F2", "Edit cell (Excel)"], ["Ctrl + ;", "Today's date (Excel)"], ["F5", "Start slideshow (PowerPoint)"]],
    mac: [["⌘ + B / I / U", "Bold / italic / underline"], ["⌘ + K", "Link"], ["⌥ + ⌘ + L", "Spelling"], ["⌃ + ;", "Today's date (Excel)"], ["⇧ + ⌘ + Enter", "Start slideshow"]],
  },
  {
    match: ["slack.exe", "discord.exe", "ms-teams.exe", "slack", "discord", "microsoft teams"],
    name: "Chat",
    win: [["Ctrl + K", "Jump to a chat"], ["Alt + ↑ / ↓", "Previous / next chat"], ["Shift + Enter", "New line"], ["↑", "Edit your last message"], ["Ctrl + Shift + M", "Mute (calls)"]],
    mac: [["⌘ + K", "Jump to a chat"], ["⌥ + ↑ / ↓", "Previous / next chat"], ["⇧ + Enter", "New line"], ["↑", "Edit your last message"], ["⇧ + ⌘ + M", "Mute (calls)"]],
  },
  {
    match: ["windowsterminal.exe", "wt.exe", "powershell.exe", "pwsh.exe", "cmd.exe", "terminal", "iterm2", "warp", "ghostty"],
    name: "Terminal",
    win: [["Ctrl + Shift + T", "New tab"], ["Ctrl + Shift + W", "Close tab"], ["Alt + Shift + D", "Split pane"], ["Ctrl + C", "Stop the command"], ["Ctrl + R", "Search history (PowerShell)"], ["Tab", "Complete"]],
    mac: [["⌘ + T", "New tab"], ["⌘ + W", "Close tab"], ["⌘ + D", "Split pane (iTerm)"], ["⌃ + C", "Stop the command"], ["⌃ + R", "Search history"], ["⌘ + K", "Clear"]],
  },
];

export function appSheet(app: string | null | undefined, mac: boolean) {
  if (!app) return null;
  const a = app.toLowerCase();
  const hit = APPS.find((x) => x.match.includes(a));
  return hit ? { name: hit.name, items: mac ? hit.mac : hit.win } : null;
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
