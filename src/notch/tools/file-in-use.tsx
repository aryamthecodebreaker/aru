import { FileLock } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "file-in-use",
  name: "What's using this file",
  blurb: "See which apps hold a file open, and close them.",
  icon: FileLock,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["file locksmith", "locked file", "in use"],
};
