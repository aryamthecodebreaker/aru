import type { FC, ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { LINUX_CAN, OS, type LinuxCan, type Os } from "../../lib/platform";
import { createStore } from "../../lib/store";
import type { PanelProps } from "../panels";

export type ToolPlatform = Os;

/** What a tool gets: panel navigation plus a short message on the notch. */
export type ToolCtx = PanelProps & {
  flash: (title: string, body?: string) => void;
  /** Something went wrong: same place as `flash`, shown as an error. */
  fail: (e: unknown) => void;
};

/** The groups the grid is split into, in order. */
export const GROUPS = ["Everyday", "Text", "Screen", "Windows", "Keys", "Files", "Developer"] as const;
export type ToolGroup = (typeof GROUPS)[number];

/** What a tile can look at for its marks. */
export type ToolState = { s: Record<string, string>; awake: boolean; barKey: string | null };

export type ToolDef = {
  /** Kebab-case. The file is ./<id>.tsx; native code is src-tauri/src/tools/<id with _>.rs. */
  id: string;
  /** Aru's own name (not PowerToys'). */
  name: string;
  /** One line under the name. */
  blurb: string;
  icon: LucideIcon;
  group: ToolGroup;
  /** Where it works. Tiles say "Windows only" / "Mac only" when it's one. */
  platforms: ToolPlatform[];
  /** On Linux, what the desktop has to allow. Left out where it doesn't. */
  linuxNeeds?: keyof LinuxCan;
  /** "soon" tiles are greyed out and stay out of the command bar. */
  status: "ready" | "soon";
  /** Extra words that find it in the command bar and the panel's search. */
  words?: string[];
  /** Whether it's working in the background right now (the tile says "On"). */
  isOn?: (state: ToolState) => boolean;
  /** A small mark beside the name, like the last colour picked. */
  mark?: (state: ToolState) => ReactNode;
  /** The keys that open it from anywhere, shown on the tile. */
  shortcut?: (state: ToolState) => string | null;
  /** Files dropped on the notch while it's open go to it, not to the Shelf. */
  takesFiles?: boolean;
  /** Pick one way to open it:
   *  Comp: its own screen inside the Tools panel (with a Back button), */
  Comp?: FC<ToolCtx>;
  /** run: a one-shot action (the command bar closes first), */
  run?: (ctx: ToolCtx) => unknown;
  /** panel: an existing panel id that already does the job. */
  panel?: string;
};

export const runsHere = (t: ToolDef) => t.platforms.includes(OS) && (OS !== "linux" || !t.linuxNeeds || LINUX_CAN[t.linuxNeeds]);

const OS_LABEL: Record<Os, string> = { windows: "Windows", mac: "Mac", linux: "Linux" };

export const onlyOn = (t: ToolDef): string | null =>
  t.platforms.length === 1 ? `${OS_LABEL[t.platforms[0]]} only` : t.platforms.length === 2 ? `${t.platforms.map((p) => OS_LABEL[p]).join(" and ")} only` : null;

/** Tools to list at all. Linux leaves out the ones it can't run rather than
 *  showing a grid of greyed-out Windows and Mac tools. */
export const listedHere = (t: ToolDef) => OS !== "linux" || runsHere(t);

/** The tool the Tools panel shows (null = the grid). The command bar sets it. */
export const openTool = createStore<string | null>(null);

/** Files dropped on the notch for the file tool that's open, until its
 *  PathPicker (files/shared.tsx) takes them. */
export const toolFiles = createStore<string[]>([]);

/** How the notch itself says something, for a tool whose panel has folded away
 *  meanwhile (it can be in the way of what's on screen). Notch.tsx sets it. */
export const onNotch: { say: ((title: string, body?: string) => void) | null } = { say: null };
