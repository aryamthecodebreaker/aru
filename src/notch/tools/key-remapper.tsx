import { Keyboard } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "key-remapper",
  name: "Key remapper",
  blurb: "Remap keys and make your own shortcuts.",
  icon: Keyboard,
  platforms: ["windows"],
  status: "soon",
  words: ["keyboard manager", "remap", "shortcut"],
};
