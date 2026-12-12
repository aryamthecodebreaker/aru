import { FileSearch } from "lucide-react";
import type { ToolDef } from "./types";

// Owner: thread "Build file tools". Status "soon" until it works end to end.
export const tool: ToolDef = {
  id: "file-previews",
  name: "File previews",
  blurb: "Previews and thumbnails for more file types.",
  icon: FileSearch,
  platforms: ["windows"],
  status: "soon",
  words: ["explorer add-ons", "preview pane", "thumbnails"],
};
