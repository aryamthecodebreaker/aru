import { FilePlus } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "file-templates",
  name: "File templates",
  blurb: "Make new files and folders from your own templates.",
  icon: FilePlus,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["new plus", "new file", "template"],
};
