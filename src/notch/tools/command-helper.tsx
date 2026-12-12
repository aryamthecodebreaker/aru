import { SquareTerminal } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "command-helper",
  name: "Command helper",
  blurb: "Suggests how to install a command that isn't found.",
  icon: SquareTerminal,
  platforms: ["windows"],
  status: "soon",
  words: ["command not found", "winget", "powershell"],
};
