import { ZoomIn } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "zoom-draw",
  name: "Zoom and draw",
  blurb: "Zoom into the screen and draw on it while presenting.",
  icon: ZoomIn,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["zoomit", "annotate", "presentation", "magnify"],
};
