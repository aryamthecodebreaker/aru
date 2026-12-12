import { Variable } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "env-vars",
  name: "Environment variables",
  blurb: "See and edit environment variables, with profiles.",
  icon: Variable,
  platforms: ["windows"],
  status: "soon",
  words: ["env", "path variable"],
};
