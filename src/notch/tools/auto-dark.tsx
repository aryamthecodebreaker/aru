import { SunMoon } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Add PowerToys-style tools to Aru". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "auto-dark",
  name: "Auto dark mode",
  blurb: "Switch between light and dark at the times you pick.",
  icon: SunMoon,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["light switch", "theme schedule", "night mode"],
};
