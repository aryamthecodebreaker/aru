import { MonitorSmartphone } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build window and keyboard tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "share-mouse",
  name: "Share mouse and keyboard",
  blurb: "Use one mouse and keyboard across your computers.",
  icon: MonitorSmartphone,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["mouse without borders", "kvm"],
};
