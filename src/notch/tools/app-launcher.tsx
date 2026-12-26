import { Rocket } from "../../ui/icons";
import { api } from "../../lib/api";
import { prettyKey } from "./screen-kit";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "app-launcher",
  name: "App launcher",
  blurb: "Open any app by name.",
  icon: Rocket,
  group: "Everyday",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  shortcut: ({ barKey }) => barKey && prettyKey(barKey),
  run: () => api.commandOpen(),
  words: ["launch a program", "run", "launcher", "open app"],
};
