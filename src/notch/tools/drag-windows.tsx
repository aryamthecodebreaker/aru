import { Move } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "drag-windows",
  name: "Drag windows anywhere",
  blurb: "Move or resize a window by holding a key and dragging anywhere in it.",
  icon: Move,
  platforms: ["windows"],
  status: "soon",
  words: ["grab and move", "alt drag"],
};
