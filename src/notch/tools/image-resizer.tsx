import { Scaling } from "../../ui/icons";
import type { ToolDef } from "./types";

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "image-resizer",
  name: "Image resizer",
  blurb: "Shrink or convert a batch of images.",
  icon: Scaling,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  panel: "converter",
  words: ["resize photos", "resize image", "shrink photo", "image converter"],
};
