import type { FC } from "react";
import type { LucideIcon } from "lucide-react";
import { IS_MAC } from "../../lib/platform";
import { createStore } from "../../lib/store";
import type { PanelProps } from "../panels";

export type ToolPlatform = "windows" | "mac";

/** What a tool gets: panel navigation plus a short message on the notch. */
export type ToolCtx = PanelProps & { flash: (title: string, body?: string) => void };

export type ToolDef = {
  /** Kebab-case. The file is ./<id>.tsx; native code is src-tauri/src/tools/<id with _>.rs. */
  id: string;
  /** Aru's own name (not PowerToys'). */
  name: string;
  /** One line under the name. */
  blurb: string;
  icon: LucideIcon;
  /** Where it works. Tiles say "Windows only" / "Mac only" when it's one. */
  platforms: ToolPlatform[];
  /** "soon" tiles are greyed out and stay out of the command bar. */
  status: "ready" | "soon";
  /** Extra words that find it in the command bar and the panel's search. */
  words?: string[];
  /** Pick one way to open it:
   *  Comp: its own screen inside the Tools panel (with a Back button), */
  Comp?: FC<ToolCtx>;
  /** run: a one-shot action (the command bar closes first), */
  run?: (ctx: ToolCtx) => unknown;
  /** panel: an existing panel id that already does the job. */
  panel?: string;
};

export const runsHere = (t: ToolDef) => t.platforms.includes(IS_MAC ? "mac" : "windows");

export const onlyOn = (t: ToolDef): string | null =>
  t.platforms.length === 1 ? (t.platforms[0] === "mac" ? "Mac only" : "Windows only") : null;

/** The tool the Tools panel shows (null = the grid). The command bar sets it. */
export const openTool = createStore<string | null>(null);
