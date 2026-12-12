import { Ruler } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "screen-ruler",
  name: "Screen ruler",
  blurb: "Measure distances and edges on screen in pixels.",
  icon: Ruler,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["measure", "pixels", "ruler"],
};
