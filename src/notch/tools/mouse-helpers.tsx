import { MousePointer2 } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "mouse-helpers",
  name: "Mouse helpers",
  blurb: "Find your pointer, highlight clicks, crosshairs, hide the cursor and more.",
  icon: MousePointer2,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["find my mouse", "crosshairs", "highlighter", "cursor"],
};
