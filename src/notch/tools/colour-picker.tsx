import { Pipette } from "lucide-react";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "colour-picker",
  name: "Colour picker",
  blurb: "Pick a colour from anywhere on screen.",
  icon: Pipette,
  platforms: ["windows", "mac"],
  status: "ready",
  run: (ctx) => ctx.pickColor(),
  words: ["sample screen color", "color picker", "eyedropper", "hex"],
};
