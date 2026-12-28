// "What's running" (src-tauri/src/system/running): the words for what Rust
// found, and what Aru remembers between looks. Nothing here may call a program
// safe or a virus: Aru can't know either.

export type Trust = "checking" | "signed" | "package" | "windows" | "unsigned" | "changed" | "untrusted" | "unreadable";
export type Maker = { trust: Trust; name: string | null };
export type Flag = "pretends" | "changed" | "untrusted" | "unsigned" | "temp" | "disguised" | "hidden" | "script";

export type Program = {
  key: string;
  name: string;
  file: string;
  exe: string | null;
  pids: number[];
  app: boolean;
  in_windows: boolean;
  me: boolean;
  maker: Maker;
  flags: Flag[];
  commands: string[];
  /** Unix seconds. */
  since: number;
  added: number | null;
  mic: boolean;
  camera: boolean;
  servers: string[];
};
export type MicUse = { what: "mic" | "camera"; name: string; exe: string | null; from: number; to: number | null };
export type Look = { programs: Program[]; uses: MicUse[]; checking: number };
export type Starter = {
  id: string;
  name: string;
  how: "signin" | "service" | "task";
  when: ("boot" | "signin" | "time" | "event" | "idle")[];
  command: string;
  exe: string | null;
  me: boolean;
  maker: Maker;
  flags: Flag[];
  added: number | null;
};

/** The oddest first. */
const ORDER: Flag[] = ["pretends", "changed", "hidden", "disguised", "temp", "untrusted", "script", "unsigned"];

export function why(flag: Flag, maker: Maker): string {
  switch (flag) {
    case "pretends":
      return "It has the name of a part of Windows, but it isn't in Windows' folder.";
    case "changed":
      return `Its file was changed after ${maker.name ?? "its maker"} signed it.`;
    case "hidden":
      return "It runs a script that keeps out of sight.";
    case "disguised":
      return "It's a program with a name made to look like a document.";
    case "temp":
      return "It runs from a folder for temporary files.";
    case "untrusted":
      return maker.name ? `It says it's from ${maker.name}, but Windows can't confirm that.` : "Windows can't confirm who signed it.";
    case "script":
      return "It starts a script, and scripts don't say who made them.";
    case "unsigned":
      return maker.name ? `It says it's from ${maker.name}, but it isn't signed, so nobody can confirm that.` : "It doesn't say who made it.";
  }
}

export const reasons = (flags: Flag[], maker: Maker) => ORDER.filter((f) => flags.includes(f)).map((f) => why(f, maker));
const rank = (flags: Flag[]) => Math.min(...flags.map((f) => ORDER.indexOf(f)));
export const oddestFirst = <T extends { flags: Flag[]; name: string }>(list: T[]): T[] => [...list].sort((a, b) => rank(a.flags) - rank(b.flags) || a.name.localeCompare(b.name));

/** Who made it, for a narrow column. */
export function madeBy(maker: Maker, me = false): string {
  if (me) return "This is Aru";
  switch (maker.trust) {
    case "checking":
      return "Checking…";
    case "signed":
      return maker.name ?? "Signed";
    case "package":
      return maker.name ?? "A Windows app";
    case "windows":
      return "Part of Windows";
    case "unsigned":
      return maker.name ? `${maker.name}, not signed` : "Maker unknown";
    case "changed":
      return "Changed since it was signed";
    case "untrusted":
      return maker.name ? `${maker.name}, not confirmed` : "Not confirmed";
    case "unreadable":
      return "Couldn't check";
  }
}

export const byMicrosoft = (maker: Maker) => maker.trust === "windows" || ((maker.trust === "signed" || maker.trust === "package") && /^microsoft\b/i.test(maker.name ?? ""));
/** Windows' own and nothing odd about it: kept together at the end. */
export const windowsOwn = (p: Program) => p.in_windows && !p.flags.length && byMicrosoft(p.maker);

/** What the parts of Windows people meet in lists like this one are for. */
const DOES: Record<string, string> = {
  "svchost.exe": "Runs Windows' services, many at once",
  "explorer.exe": "The taskbar, desktop and folders",
  "dwm.exe": "Draws every window on the screen",
  "csrss.exe": "A core part of Windows",
  "smss.exe": "Starts Windows' sessions",
  "wininit.exe": "Starts Windows",
  "winlogon.exe": "Signs you in and out",
  "logonui.exe": "The sign-in screen",
  "services.exe": "Starts and stops services",
  "lsass.exe": "Checks passwords and sign-ins",
  "lsaiso.exe": "Keeps sign-in secrets apart",
  "fontdrvhost.exe": "Draws fonts",
  "sihost.exe": "Start menu, taskbar and notifications",
  "taskhostw.exe": "Runs Windows' scheduled tasks",
  "spoolsv.exe": "Printing",
  "audiodg.exe": "Sound",
  "conhost.exe": "The window around command lines",
  "openconsole.exe": "The window around command lines",
  "windowsterminal.exe": "Command line windows",
  "cmd.exe": "Runs typed commands",
  "powershell.exe": "Runs typed commands and scripts",
  "pwsh.exe": "Runs typed commands and scripts",
  "dllhost.exe": "Runs small parts for other programs",
  "rundll32.exe": "Runs small parts for other programs",
  "runtimebroker.exe": "Checks what Windows apps may use",
  "ctfmon.exe": "Typing, languages and the emoji keyboard",
  "textinputhost.exe": "Typing, languages and the emoji keyboard",
  "tabtip.exe": "The touch keyboard",
  "searchindexer.exe": "Makes searching your files fast",
  "searchhost.exe": "Windows' search box",
  "searchprotocolhost.exe": "Makes searching your files fast",
  "searchfilterhost.exe": "Makes searching your files fast",
  "startmenuexperiencehost.exe": "The Start menu",
  "shellexperiencehost.exe": "Parts of the taskbar",
  "shellhost.exe": "Parts of the taskbar",
  "applicationframehost.exe": "Frames around Windows apps",
  "systemsettings.exe": "Windows' Settings",
  "lockapp.exe": "The lock screen",
  "wmiprvse.exe": "Tells programs about this computer",
  "wudfhost.exe": "Drivers for things you plug in",
  "smartscreen.exe": "Warns about unknown downloads",
  "msmpeng.exe": "Microsoft Defender, Windows' antivirus",
  "nissrv.exe": "Microsoft Defender's network checks",
  "mpdefendercoreservice.exe": "Microsoft Defender, Windows' antivirus",
  "securityhealthservice.exe": "Windows Security",
  "securityhealthsystray.exe": "Windows Security's icon",
  "msedgewebview2.exe": "Shows web pages inside other apps, Aru too",
  "widgets.exe": "Windows' widgets",
  "widgetservice.exe": "Windows' widgets",
  "trustedinstaller.exe": "Installs Windows updates",
  "tiworker.exe": "Installs Windows updates",
  "usocoreworker.exe": "Looks for Windows updates",
  "mousocoreworker.exe": "Looks for Windows updates",
  "dashost.exe": "Connects to devices nearby",
  "aggregatorhost.exe": "Collects Windows' diagnostic data",
  "compattelrunner.exe": "Sends Microsoft diagnostic data",
  system: "The heart of Windows",
  registry: "Windows' settings, kept in memory",
  "secure system": "Keeps secrets apart from everything else",
  "memory compression": "Makes room in memory",
};
/** Only for Microsoft's own: anyone can use the name. */
export const does = (p: Program) => (byMicrosoft(p.maker) && !p.flags.includes("pretends") ? (DOES[p.file.toLowerCase()] ?? null) : null);

const WHEN = { boot: "When Windows starts", signin: "When you sign in", time: "On a schedule", event: "When something happens", idle: "When you're away" } as const;
export const startsWhen = (s: Starter) => (s.how === "signin" ? "When you sign in" : s.how === "service" ? "With Windows" : s.when.map((w, i) => (i ? WHEN[w].toLowerCase().replace("windows", "Windows") : WHEN[w])).join(", "));

// ------------------------------------------------------- what you said you know

/** Tied to the reasons: a new reason for the same program asks again. */
export const knownKey = (id: string, flags: Flag[]) => `${id}|${[...flags].sort().join(",")}`;
export const KNOWN = "running.known";
export function readKnown(value: string | undefined): string[] {
  try {
    const v: unknown = JSON.parse(value || "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

// ---------------------------------------------------------- what's new since

/** Every starter Aru has met, and when. `from` is the first look, when
 *  everything was already there and so nothing was new. */
export type Seen = { from: number; ids: Record<string, number> };
export const NEW_FOR = 7 * 86_400;

/** Updaters put their version, or a number made up on the spot, in a task's name. */
export const steady = (id: string) =>
  id
    .replace(/\{[0-9a-f-]+\}/gi, "#")
    .replace(/s-1-\d+(-\d+)+/gi, "#")
    .replace(/\d+(\.\d+)+/g, "#");

export function meet(seen: Seen | null, ids: string[], now: number): Seen {
  const next: Seen = seen ? { from: seen.from, ids: { ...seen.ids } } : { from: now, ids: {} };
  for (const id of ids.map(steady)) next.ids[id] ??= now;
  return next;
}

/** When a starter turned up, if that was after the first look and lately. */
export function newSince(seen: Seen, id: string, now: number): number | null {
  const at = seen.ids[steady(id)];
  return at != null && at > seen.from && now - at < NEW_FOR ? at : null;
}
