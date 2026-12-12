import { ClipboardType } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Add PowerToys-style tools to Aru". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "paste-as",
  name: "Paste as",
  blurb: "Copy text as plain text, tidy JSON, or in another case.",
  icon: ClipboardType,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["plain text", "advanced paste", "json", "uppercase", "lowercase"],
};
