import { Scaling } from "lucide-react";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "image-resizer",
  name: "Image resizer",
  blurb: "Resize and convert a batch of images at once.",
  icon: Scaling,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  panel: "converter",
  words: ["resize photos", "resize image", "shrink photo", "image converter"],
};
