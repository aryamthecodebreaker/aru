import { AppWindow } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "window-hopper",
  name: "Window hopper",
  blurb: "Cycle through the windows of the app you're in.",
  icon: AppWindow,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["switch windows", "same app windows"],
};
