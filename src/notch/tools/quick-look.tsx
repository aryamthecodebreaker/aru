import { Eye } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "quick-look",
  name: "Quick look",
  blurb: "Preview any file without opening an app.",
  icon: Eye,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["peek", "preview"],
};
