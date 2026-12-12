import { Languages } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build screen and mouse tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "accent-picker",
  name: "Accent picker",
  blurb: "Type accented letters by holding a key.",
  icon: Languages,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["quick accent", "diacritics", "special characters"],
};
