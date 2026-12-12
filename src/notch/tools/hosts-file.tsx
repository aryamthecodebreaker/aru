import { Server } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "hosts-file",
  name: "Hosts file",
  blurb: "Edit the hosts file safely.",
  icon: Server,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["hosts editor", "dns", "block site"],
};
