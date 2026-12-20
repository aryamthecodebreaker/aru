import { Move } from "lucide-react";
import { ToggleRow } from "./screen-kit";
import type { ToolDef } from "./types";

function DragScreen() {
  return (
    <div className="sk">
      <ToggleRow setting="tool.drag-windows.on" label="Drag windows from anywhere">
        Hold Alt and drag anywhere inside a window to move it. Alt and right-drag resizes it from the nearest corner.
      </ToggleRow>
      <p className="faint">Windows running as administrator can't be moved this way unless Aru runs as administrator too.</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "drag-windows",
  name: "Drag windows",
  blurb: "Hold Alt and drag anywhere in a window to move or resize it.",
  icon: Move,
  platforms: ["windows"],
  status: "ready",
  words: ["move without title bar", "move window", "alt drag", "resize", "grab"],
  Comp: DragScreen,
};
