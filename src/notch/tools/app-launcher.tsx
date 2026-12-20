import { Rocket } from "lucide-react";
import { api } from "../../lib/api";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "app-launcher",
  name: "App launcher",
  blurb: "Open any app from the keyboard.",
  icon: Rocket,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  run: () => api.commandOpen(),
  words: ["launch a program", "run", "launcher", "open app"],
};
