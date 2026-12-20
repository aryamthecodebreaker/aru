import { Command } from "lucide-react";
import { api } from "../../lib/api";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "command-bar",
  name: "Command bar",
  blurb: "Run commands, maths, conversions and more from one box.",
  icon: Command,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  run: () => api.commandOpen(),
  words: ["calculate and convert", "command palette", "search"],
};
