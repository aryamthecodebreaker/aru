import { FileCode } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "registry-viewer",
  name: "Registry file viewer",
  blurb: "Look inside .reg files before you run them.",
  icon: FileCode,
  platforms: ["windows"],
  status: "soon",
  words: ["registry preview", "reg file"],
};
