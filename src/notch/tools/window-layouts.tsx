import { LayoutDashboard } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "window-layouts",
  name: "Window layouts",
  blurb: "Snap windows into layouts you design.",
  icon: LayoutDashboard,
  platforms: ["windows"],
  status: "soon",
  words: ["fancyzones", "snap", "zones", "tile windows"],
};
