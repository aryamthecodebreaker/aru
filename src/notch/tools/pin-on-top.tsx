import { Pin } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Add PowerToys-style tools to Aru". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "pin-on-top",
  name: "Pin on top",
  blurb: "Keep any window above all the others.",
  icon: Pin,
  platforms: ["windows"],
  status: "soon",
  words: ["always on top", "float window", "pin window"],
};
