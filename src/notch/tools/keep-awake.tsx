import { Coffee } from "../../ui/icons";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "keep-awake",
  name: "Keep awake",
  blurb: "Stop the computer sleeping for a while.",
  icon: Coffee,
  group: "Everyday",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  isOn: ({ awake }) => awake,
  panel: "controls",
  words: ["prevent sleep", "awake", "caffeine", "no sleep"],
};
