import { Replace } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "bulk-rename",
  name: "Bulk rename",
  blurb: "Rename many files at once with find and replace.",
  icon: Replace,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["power rename", "rename files", "regex"],
};
