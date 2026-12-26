import { Command } from "../../ui/icons";
import { api } from "../../lib/api";
import { prettyKey } from "./screen-kit";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "command-bar",
  name: "Command bar",
  blurb: "Apps, sums and more.",
  icon: Command,
  group: "Everyday",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  shortcut: ({ barKey }) => barKey && prettyKey(barKey),
  run: () => api.commandOpen(),
  words: ["calculate and convert", "command palette", "search"],
};
