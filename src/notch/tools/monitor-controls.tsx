import { Monitor } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "monitor-controls",
  name: "Monitor controls",
  blurb: "Change external monitor brightness, contrast and input.",
  icon: Monitor,
  platforms: ["windows"],
  status: "soon",
  words: ["power display", "brightness", "ddc"],
};
