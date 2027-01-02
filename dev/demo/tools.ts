// Demo answers for the Tools panel: `tool:action` -> what the Rust side in
// src-tauri/src/tools would say. Everything is made up and kept in memory,
// so switching, saving and ending things in the demo shows the result.
// An action with no answer here throws, like it would in the app.

type Args = any;
type Answers = Record<string, (args: Args) => unknown>;

const NOW = Date.now();
const DAY = 86_400_000;
const HOME = "C:/Users/alex";

/** What the file dialogs "pick" in the demo. */
export const DEMO_FILES = ["IMG_2041.jpg", "IMG_2042.jpg", "IMG_2043.jpg", "IMG_2044.png", "holiday notes.txt"].map((n) => `${HOME}/Pictures/Goa trip/${n}`);
export const DEMO_FOLDER = `${HOME}/Documents`;

/** The open dialog: folders give one folder, `.reg` filters one .reg file. */
export function dialogOpen(a: Args) {
  const o = a?.options ?? {};
  if (o.directory) return [DEMO_FOLDER];
  if (o.filters?.some((f: any) => f.extensions?.includes("reg"))) return [`${HOME}/Downloads/dark-title-bars.reg`];
  return o.multiple ? DEMO_FILES : [`${DEMO_FOLDER}/README.md`];
}

const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

const svg = (a: string, b: string) =>
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 160"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="220" height="160" fill="url(#g)"/><circle cx="160" cy="48" r="20" fill="#fff" opacity=".75"/><path d="M0 160 70 80l45 45 35-30 70 65z" fill="#000" opacity=".28"/></svg>`,
  );

// ---------------------------------------------------------------- windows

const WINDOWS = [
  { handle: 101, title: "Q1 roadmap.pdf - Reader", app: "reader", pinned: true },
  { handle: 102, title: "Inbox - alex@example.com", app: "browser", pinned: false },
  { handle: 103, title: "Calculator", app: "calculator", pinned: false },
  { handle: 104, title: "notch-hero.png - Photos", app: "photos", pinned: false },
];
const HOPPER = [
  { id: "1", app: "browser", title: "Inbox - alex@example.com", minimized: false },
  { id: "2", app: "browser", title: "Flight status: BLR to GOI", minimized: false },
  { id: "3", app: "browser", title: "Issue 186 · website", minimized: true },
  { id: "4", app: "code", title: "panel.tsx - website", minimized: false },
  { id: "5", app: "code", title: "main.rs - api", minimized: false },
  { id: "6", app: "reader", title: "Q1 roadmap.pdf", minimized: false },
  { id: "7", app: "photos", title: "notch-hero.png", minimized: true },
];
const CAPTURE = [
  { name: "Code", path: "C:/Apps/code.exe", args: "", title: "panel.tsx - website", rect: { x: 0, y: 0, w: 1280, h: 1400 }, state: "normal" },
  { name: "Browser", path: "C:/Apps/browser.exe", args: "", title: "Inbox - alex@example.com", rect: { x: 1280, y: 0, w: 1280, h: 900 }, state: "normal" },
  { name: "Terminal", path: "C:/Apps/terminal.exe", args: "", title: "PowerShell", rect: { x: 1280, y: 900, w: 1280, h: 500 }, state: "normal" },
  { name: "Music", path: "C:/Apps/music.exe", args: "", title: "Midnight Lake", rect: { x: 0, y: 0, w: 2560, h: 1400 }, state: "max" },
];
const MONITORS = [
  { id: "m0", name: "Built-in display", internal: true, brightness: { value: 65, max: 100 }, contrast: null, volume: null, input: null, inputs: [] as number[] },
  { id: "m1", name: "Studio 27", internal: false, brightness: { value: 40, max: 100 }, contrast: { value: 75, max: 100 }, volume: { value: 20, max: 100 }, input: 0x0f, inputs: [0x0f, 0x11, 0x12, 0x1b] },
];
const LEVELS = { 0x10: "brightness", 0x12: "contrast", 0x62: "volume" } as const;

// ------------------------------------------------------------------ files

const README = "# Website\n\nThe shop front, rebuilt.\n\n- Hero loads in **0.8 s**\n- Cart works offline\n\n```\nnpm run dev\n```\n";
const FOLDER: [string, string, number, string?][] = [
  ["Invoices", "folder", 0],
  ["Website", "folder", 0],
  ["beach.jpg", "image", 3.1e6],
  ["logo.svg", "svg", 4200],
  ["Q1 roadmap.pdf", "pdf", 2.4e6],
  ["README.md", "markdown", 410, README],
  ["budget.csv", "csv", 1900, "Month,Rent,Food\nOct,1200,410\nNov,1200,388\nDec,1200,455"],
  ["server.ts", "code", 5200, "import { serve } from \"bun\";\n\nserve({\n  port: 3000,\n  fetch: () => new Response(\"ok\"),\n});"],
  ["settings.json", "json", 640, "{\n  \"theme\": \"dark\",\n  \"tabSize\": 2\n}"],
  ["voice memo.mp3", "audio", 1.2e6],
];
const cards = (folder: string) =>
  FOLDER.map(([name, kind, size]) => ({ name, path: `${folder}/${name}`, dir: kind === "folder", size, modified_ms: NOW - 2 * DAY, kind, lang: kind === "code" ? "typescript" : "", ext: name.includes(".") ? name.split(".").pop()!.toUpperCase() : "" }));

function preview(path: string) {
  const [name, kind, size, text] = FOLDER.find((f) => f[0] === base(path)) ?? [base(path), /\.\w+$/.test(path) ? "text" : "folder", 2100, "Goa, 14 to 18 December\nBook the ferry\nSunscreen!"];
  const p = { path, name, kind: kind as string, mime: "text/plain", lang: "", size, modified_ms: NOW - 2 * DAY, created_ms: NOW - 9 * DAY, readonly: false, hidden: false, text: text ?? null, truncated: false, data: null, width: null, height: null, rows: null, more_rows: false, entries: null, item_count: null, hex: null, note: null } as Record<string, unknown>;
  if (kind === "folder") Object.assign(p, { entries: cards(path).map(({ name, path, dir, size, modified_ms }) => ({ name, path, dir, size, modified_ms })), item_count: FOLDER.length, text: null });
  if (kind === "csv") p.rows = String(text).split("\n").map((l) => l.split(","));
  if (kind === "image" || kind === "svg") Object.assign(p, { kind: "svg", text: decodeURIComponent(svg("#f2a65a", "#3b5b92").split(",").slice(1).join(",")), width: 220, height: 160 });
  if (kind === "pdf" || kind === "audio") p.note = "The demo has no real files to play or page through.";
  return p;
}

type Opts = { find: string; replace: string; regex: boolean; match_case: boolean; all: boolean; case: string; number: boolean; number_start: number; number_pad: number };
/** A small stand-in for bulk_rename.rs: enough to show the live preview. */
function renamePlan({ paths, opts: o }: { paths: string[]; opts: Opts }) {
  const seen = new Set<string>();
  const re = o.find ? new RegExp(o.regex ? o.find : o.find.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), `${o.all ? "g" : ""}${o.match_case ? "" : "i"}`) : null;
  return paths.map((from, i) => {
    const name = base(from);
    const dot = name.lastIndexOf(".");
    const ext = dot > 0 ? name.slice(dot) : "";
    const n = String(o.number_start + i).padStart(o.number_pad, "0");
    let stem = dot > 0 ? name.slice(0, dot) : name;
    if (re) stem = stem.replace(re, o.replace.replace("{n}", n));
    if (o.case === "lower") stem = stem.toLowerCase();
    if (o.case === "upper") stem = stem.toUpperCase();
    if (o.case === "title") stem = stem.toLowerCase().replace(/(^|\s)\S/g, (c) => c.toUpperCase());
    if (o.case === "sentence") stem = stem.charAt(0).toUpperCase() + stem.slice(1).toLowerCase();
    if (o.number) stem = `${stem} ${n}`;
    const to = stem + ext;
    const problem = !stem.trim() ? "The name would be empty" : seen.has(to.toLowerCase()) ? "Two files would get this name" : null;
    seen.add(to.toLowerCase());
    return { from, to: from.slice(0, from.length - name.length) + to, name_from: name, name_to: to, changed: to !== name, problem };
  });
}

const HOLDERS = [
  { pid: 8124, name: "Photos", exe: "C:/Apps/photos.exe", files: [DEMO_FILES[0], DEMO_FILES[1]], can_end: true },
  { pid: 1310, name: "Backup", exe: "C:/Apps/backup.exe", files: DEMO_FILES, can_end: true },
  { pid: 912, name: "Search indexer", exe: null, files: [DEMO_FILES[4]], can_end: false },
];
const TEMPLATES = [
  { name: "Project $YYYY-$MM-$DD", path: "T/Project", dir: true, size: 11 },
  { name: "Notes $YYYY-$MM-$DD.md", path: "T/Notes", dir: false, size: 24 },
  { name: "Script.py", path: "T/Script.py", dir: false, size: 74 },
  { name: "Web page.html", path: "T/Web page.html", dir: false, size: 196 },
];
let HOSTS: unknown[] = [
  { kind: "raw", text: "# Copyright (c) Example Corp." },
  { kind: "entry", enabled: true, address: "127.0.0.1", names: ["shop.local", "www.shop.local"], comment: "website project" },
  { kind: "entry", enabled: true, address: "192.168.1.40", names: ["nas"], comment: "" },
  { kind: "entry", enabled: false, address: "0.0.0.0", names: ["news.example.com"], comment: "blocked with Aru" },
];

const REG = 'Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Example\\Theme]\n"DarkTitleBars"=dword:00000001\n"Accent"="amber"\n"OldAccent"=-\n\n[HKEY_CURRENT_USER\\Software\\Example\\Panels]\n"Columns"=dword:00000004\n\n[-HKEY_CURRENT_USER\\Software\\Example\\Beta]\n';
const REG_PARSED = {
  version: "5.00",
  problems: [],
  needs_admin: false,
  keys: [
    {
      path: "HKEY_CURRENT_USER\\Software\\Example\\Theme", delete: false, exists: true,
      values: [
        { name: "DarkTitleBars", kind: "DWORD", data: "1", delete: false, current: "0", same: false },
        { name: "Accent", kind: "String", data: "amber", delete: false, current: "amber", same: true },
        { name: "OldAccent", kind: "", data: "", delete: true, current: "blue", same: false },
      ],
    },
    { path: "HKEY_CURRENT_USER\\Software\\Example\\Panels", delete: false, exists: false, values: [{ name: "Columns", kind: "DWORD", data: "4", delete: false, current: null, same: false }] },
    { path: "HKEY_CURRENT_USER\\Software\\Example\\Beta", delete: true, exists: true, values: [] },
  ],
};

type Var = { name: string; value: string; expand: boolean };
const v = (name: string, value: string, expand = false): Var => ({ name, value, expand });
const VARS: { user: Var[]; system: Var[]; supported: boolean } = {
  supported: true,
  user: [
    v("EDITOR", "code"),
    v("JAVA_HOME", "C:\\Java\\jdk-21"),
    v("Path", "C:\\Users\\alex\\bin;C:\\Users\\alex\\AppData\\Local\\Programs\\code\\bin;C:\\Users\\alex\\.cargo\\bin;C:\\Users\\alex\\.cargo\\bin"),
    v("TEMP", "%USERPROFILE%\\AppData\\Local\\Temp", true),
  ],
  system: [v("ComSpec", "%SystemRoot%\\system32\\cmd.exe", true), v("NUMBER_OF_PROCESSORS", "16"), v("OS", "Windows_NT"), v("Path", "C:\\Windows\\system32;C:\\Windows;C:\\Program Files\\Git\\cmd")],
};
const HISTORY: { at: number; scope: string; name: string; old: Var | null; new: Var | null }[] = [
  { at: NOW - 3_600_000, scope: "user", name: "EDITOR", old: v("EDITOR", "notepad"), new: v("EDITOR", "code") },
];
function setVar({ scope, old_name, var: next }: { scope: "user" | "system"; old_name: string | null; var: Var | null }) {
  const list = VARS[scope];
  const i = list.findIndex((x) => x.name === (old_name ?? next?.name));
  HISTORY.unshift({ at: Date.now(), scope, name: next?.name ?? old_name ?? "", old: i >= 0 ? list[i] : null, new: next });
  if (i >= 0) list.splice(i, 1);
  if (next) list.push(next);
  list.sort((a, b) => a.name.localeCompare(b.name));
  return null;
}

// ----------------------------------------------- helper, sharing, overlay

const PACKAGES: Record<string, string> = { jq: "jqlang.jq", rg: "BurntSushi.ripgrep.MSVC", git: "Git.Git", ffmpeg: "Gyan.FFmpeg", node: "OpenJS.NodeJS.LTS" };
let cloudSent = 0;
const helper = { shells: [{ name: "PowerShell 7", path: `${HOME}/Documents/PowerShell/profile.ps1`, on: false }, { name: "Windows PowerShell", path: `${HOME}/Documents/WindowsPowerShell/profile.ps1`, on: false }], blocked: null, manager: "windows" };
const mouse = { clickLock: false };

/** The frozen screenshot the ruler and zoom draw on: a made-up desktop. */
function shot() {
  const c = document.createElement("canvas");
  [c.width, c.height] = [innerWidth, innerHeight];
  const g = c.getContext("2d")!;
  const box = (x: number, y: number, w: number, h: number, fill: string) => ((g.fillStyle = fill), g.fillRect(x, y, w, h));
  box(0, 0, c.width, c.height, "#24344d");
  box(140, 110, 620, 420, "#f4f4f6");
  box(140, 110, 620, 34, "#dcdce2");
  box(172, 176, 250, 150, "#7aa2f7");
  box(446, 176, 282, 18, "#c4c4cc");
  box(446, 208, 220, 18, "#c4c4cc");
  box(446, 280, 120, 46, "#2b2b31");
  box(820, 220, 300, 260, "#17171a");
  return { w: c.width, h: c.height, url: c.toDataURL() };
}

/** Chrome's profiles: two open, one closed (its change waits). */
const CHROME = [
  { dir: "Default", name: "Alex", email: "alex.demo@gmail.com", color: "#1a73e8", gmail: true, side: true, open: true },
  { dir: "Profile 1", name: "Photos", email: "alex.photos.demo@gmail.com", color: "#a142f4", gmail: true, side: false, open: false },
  { dir: "Profile 2", name: "Studio", email: "alex.studio@example.com", color: "#e8710a", gmail: false, side: false, open: true },
  { dir: "Profile 3", name: "Side projects", email: null, color: "#188038", gmail: false, side: false, open: false },
].map((p) => ({ ...p, picture: null, pending: false, old: false }));

export function toolAnswers(settings: Record<string, string>): Answers {
  const key = (id: string, combo: string) => ({ key: settings[id] || combo, default: combo, active: true, setting: id });
  const share = () => {
    const on = settings["tool.share-mouse.on"] === "1";
    return { on, code: settings["tool.share-mouse.code"] ?? "", side: settings["tool.share-mouse.side"] ?? "right", name: "ALEX-DESK", connected: null, mode: "local", error: null, found: on ? [{ name: "ALEX-LAPTOP", addr: "192.168.1.31" }] : [], side_mismatch: false };
  };
  return {
    "auto-dark:status": () => ({ dark: true, wanted: true, on: settings["tool.auto-dark.on"] === "1" }),
    "text-grab:grab": () => ({ text: "Q1 roadmap: final draft\nLock scope before Thursday's review.\nOpen questions on page 4." }),

    "pin-on-top:windows": () => WINDOWS.map((w) => ({ ...w })),
    "pin-on-top:toggle": ({ handle }) => {
      const w = WINDOWS.find((x) => x.handle === handle)!;
      w.pinned = !w.pinned;
      return { ...w };
    },
    "pin-on-top:toggle_front": () => ({ ...WINDOWS[0], pinned: true }),

    "cloud-tasks:setup": () => ({ installed: new URLSearchParams(location.search).get("claude") !== "none", projects: [{ path: `${HOME}/code/shop`, name: "shop" }, { path: `${HOME}/code/garden-site`, name: "garden-site" }] }),
    "cloud-tasks:account": () => ({ signed_in: true, email: "alex@example.com" }),
    // "garden-site" isn't on GitHub, so Claude Code asks first.
    "cloud-tasks:start": ({ folder }) =>
      new Promise((done) =>
        setTimeout(
          () => done(folder.endsWith("shop") ? { id: `session_01Demo${++cloudSent}` } : { ask: { text: "Upload this repository to Anthropic?\nThis cloud session isn't starting from GitHub, so Claude Code would upload your local repository instead.", options: ["No, don't start the session", "Yes, upload it and don't ask again for this repository"] } }),
          600,
        ),
      ),
    "cloud-tasks:answer": ({ option }) => {
      if (option.startsWith("No")) throw "Nothing was uploaded and no cloud session was started.";
      return { id: `session_01Demo${++cloudSent}` };
    },
    "cloud-tasks:cancel": () => null,
    "cloud-tasks:send": () => null,
    // `?t3` has T3 Code, `?t3=off` has it closed.
    "cloud-tasks:t3-setup": () => {
      const t3 = new URLSearchParams(location.search).get("t3");
      return {
        installed: t3 !== null,
        running: t3 !== null && t3 !== "off",
        agents: [
          { id: "claudeAgent", name: "Claude", models: [{ id: "claude-opus-5-6", name: "Claude Opus 5.6" }, { id: "claude-sonnet-5-6", name: "Claude Sonnet 5.6" }] },
          { id: "codex", name: "Codex", models: [{ id: "gpt-6-astra", name: "GPT-6-Astra" }] },
        ],
        projects: [{ path: `${HOME}/code/shop`, name: "shop" }],
      };
    },
    "cloud-tasks:t3-start": ({ agent }) => ({ id: `mcp:demo-${agent}` }),
    "cloud-tasks:t3-send": () => null,
    "cloud-tasks:t3-look": () => ({ state: "done", answer: "Added the test. All 42 pass." }),
    "cloud-tasks:t3-show": () => null,
    "chrome-tabs:list": () => CHROME.map((p) => ({ ...p })),
    "chrome-tabs:set": ({ dirs, on }) => {
      for (const p of CHROME.filter((c) => dirs.includes(c.dir) && c.side !== on)) {
        p.side = on;
        p.pending = !p.open && !p.pending;
      }
      return CHROME.map((p) => ({ ...p }));
    },

    "screen-ruler:status": () => ({ shortcut: key("tool.screen-ruler.key", "win+alt+l") }),
    "screen-ruler:open": () => null,
    "zoom-draw:status": () => ({ shortcut: key("tool.zoom-draw.key", "win+alt+z") }),
    "zoom-draw:open": () => null,
    "window-crop:status": () => ({ shortcut: key("tool.window-crop.key", "win+alt+c") }),
    "window-crop:open": () => null,
    "mouse-helpers:status": () => ({ ...mouse, windows: true, manyScreens: new URLSearchParams(location.search).get("screens") !== "1", keys: { jump: key("tool.mouse-helpers.jump-key", "win+alt+j"), rings: key("tool.mouse-helpers.rings-key", "win+alt+h"), cross: key("tool.mouse-helpers.cross-key", "win+alt+x") } }),
    "mouse-helpers:click-lock": ({ on }) => ({ on: (mouse.clickLock = on) }),
    "mouse-helpers:jump": () => null,
    "mouse-helpers:spotlight": () => null,
    "mouse-helpers:follow": () => null,
    // The overlay page itself (?w=overlay&mode=ruler|zoom|jump|crop|follow).
    "mouse-helpers:hello": () => {
      const kind = new URLSearchParams(location.search).get("mode") ?? "none";
      return {
        mon: { x: 0, y: 0, w: innerWidth, h: innerHeight, unit: 1 },
        mode: kind === "crop" ? { kind, x: 140, y: 110, w: 620, h: 420, title: "Q1 roadmap" } : { kind: kind === "follow" ? "none" : kind },
        fx: { rings: false, cross: false, spot: false, follow: kind === "follow", accent: null, accent_mon: 0 },
        cursor: [600, 300],
        mac: false,
      };
    },
    "mouse-helpers:shot": shot,
    "mouse-helpers:jump-data": () => ({ screens: [{ x: 0, y: 0, w: 2560, h: 1440, img: null }, { x: 2560, y: 200, w: 1920, h: 1080, img: null }], at: [600, 300] }),
    "mouse-helpers:jump-to": () => null,
    "mouse-helpers:crop-make": () => null,
    "mouse-helpers:close": () => null,

    "bulk-rename:preview": (a) => ({ items: renamePlan(a), left_out: 0 }),
    "bulk-rename:apply": (a) => ({ renamed: renamePlan(a).filter((p) => p.changed && !p.problem).map(({ from, to }) => ({ from, to })), failed: [] }),
    "bulk-rename:undo": ({ done }) => ({ renamed: done.map((d: any) => ({ from: d.to, to: d.from })), failed: [] }),
    "file-in-use:find": () => ({ holders: HOLDERS.map((h) => ({ ...h })), checked: 5, truncated: false, cut: false, partial: null }),
    "file-in-use:end": ({ pids }) => {
      const before = HOLDERS.length;
      for (const pid of pids) HOLDERS.splice(HOLDERS.findIndex((h) => h.pid === pid), 1);
      return before - HOLDERS.length;
    },
    "quick-look:preview": ({ path }) => preview(path),
    "file-previews:home": () => ["Desktop", "Documents", "Downloads", "Pictures"].map((n) => [n, `${HOME}/${n}`]),
    "file-previews:gallery": ({ path }) => ({ path, parent: path.split("/").length > 3 ? path.slice(0, path.lastIndexOf("/")) : null, cards: cards(path), total: FOLDER.length }),
    "file-previews:faces": ({ paths }) => ({
      thumbs: Object.fromEntries(paths.filter((p: string) => /\.(jpg|svg)$/.test(p)).map((p: string) => [p, p.endsWith("jpg") ? svg("#f2a65a", "#3b5b92") : svg("#7bd389", "#1d4e4e")])),
      snippets: Object.fromEntries(FOLDER.filter((f) => f[3]).flatMap(([n, , , t]) => paths.filter((p: string) => base(p) === n).map((p: string) => [p, t]))),
    }),
    "file-templates:list": () => ({ folder: `${HOME}/AppData/Roaming/dev.aru.app/templates`, items: TEMPLATES.map((t) => ({ ...t })) }),
    "file-templates:create": ({ template, target, name }) => `${target}/${name || TEMPLATES.find((t) => t.path === template)!.name.replace("$YYYY-$MM-$DD", "2026-12-09")}`,
    "file-templates:add": ({ from }) => {
      TEMPLATES.push({ name: base(from), path: `T/${base(from)}`, dir: !/\.\w+$/.test(from), size: 1200 });
      return `T/${base(from)}`;
    },
    "file-templates:remove": ({ template }) => void TEMPLATES.splice(TEMPLATES.findIndex((t) => t.path === template), 1),
    "hosts-file:read": () => ({ path: "C:/Windows/System32/drivers/etc/hosts", lines: structuredClone(HOSTS), stamp: "1" }),
    "hosts-file:save": ({ lines }) => ((HOSTS = structuredClone(lines)), "2"),
    "hosts-file:backups": () => `${HOME}/AppData/Roaming/dev.aru.app/hosts-backups`,
    "registry-viewer:open": ({ path }) => ({ path, text: REG, parsed: REG_PARSED }),
    "registry-viewer:parse": () => REG_PARSED,
    "registry-viewer:import": () => null,
    "registry-viewer:jump": () => null,
    "env-vars:list": () => structuredClone(VARS),
    "env-vars:history": () => structuredClone(HISTORY),
    "env-vars:set": setVar,
    "env-vars:ask": () => null,

    "window-layouts:screens": () => [{ w: 2560, h: 1440 }],
    "window-layouts:apply": () => null,
    "window-layouts:snap": () => ({ app: "Browser" }),
    "window-layouts:fill": () => ({ placed: 3 }),
    "app-sets:capture": () => structuredClone(CAPTURE),
    "app-sets:launch": ({ apps }) => ({ moved: 1, started: apps.length - 1, failed: [] }),
    "key-remapper:apps": () => ["browser.exe", "code.exe", "photos.exe", "reader.exe"],
    "key-remapper:apply": () => null,
    "shortcut-sheet:front_app": () => ({ app: "code.exe" }),
    "shortcut-sheet:apply": () => null,
    "share-mouse:status": share,
    "share-mouse:apply": share,
    "share-mouse:new_code": () => "KQ7M-3XTP",
    "command-helper:status": () => structuredClone(helper),
    "command-helper:set": ({ on }) => (helper.shells.forEach((s) => (s.on = on)), structuredClone(helper)),
    "command-helper:allow_scripts": () => structuredClone(helper),
    "command-helper:lookup": ({ command }) => ({ tip: PACKAGES[command] ? `winget install --id ${PACKAGES[command]} -e` : null }),
    "monitor-controls:list": () => structuredClone(MONITORS),
    "monitor-controls:set": ({ id, code, value }) => {
      const m = MONITORS.find((x) => x.id === id)!;
      const kind = LEVELS[code as keyof typeof LEVELS];
      if (kind) m[kind]!.value = value;
      else m.input = value;
      return null;
    },
    "window-hopper:list": () => structuredClone(HOPPER),
    "window-hopper:focus": () => null,
    "window-hopper:apply": () => true,
  };
}
