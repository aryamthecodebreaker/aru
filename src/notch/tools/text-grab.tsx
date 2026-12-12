import { ScanText } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Add PowerToys-style tools to Aru". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "text-grab",
  name: "Text grab",
  blurb: "Drag a box over anything on screen and copy its text.",
  icon: ScanText,
  platforms: ["windows", "mac"],
  status: "soon",
  words: ["ocr", "copy text from screen", "text extractor", "screenshot text"],
};
