import { Crop } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "window-crop",
  name: "Window crop",
  blurb: "Crop part of a window into its own small live window.",
  icon: Crop,
  platforms: ["windows"],
  status: "soon",
  words: ["crop and lock", "thumbnail window"],
};
