import { BookKey } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "shortcut-sheet",
  name: "Shortcut cheat sheet",
  blurb: "See the keyboard shortcuts for Windows and your apps.",
  icon: BookKey,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["shortcut guide", "keyboard shortcuts"],
};
