import { Layers } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "app-sets",
  name: "App sets",
  blurb: "Open a set of apps in their places with one click.",
  icon: Layers,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["workspaces", "launch set"],
};
