import { Move } from "lucide-react";
import { Keys, ToggleRow } from "./screen-kit";
import type { ToolDef } from "./types";

function DragScreen() {
  return (
    <div className="sk">
      <div className="sk-card">
        <ToggleRow setting="tool.drag-windows.on" label="Drag windows from anywhere">
          No need to aim for the title bar or the thin edge: anywhere inside the window works.
        </ToggleRow>
        <Keys
          rows={[
            [["Alt", "Drag"], "Move the window"],
            [["Alt", "Right-drag"], "Resize it from the nearest corner"],
          ]}
        />
      </div>
      <p className="faint">Windows running as administrator can't be moved this way unless Aru runs as administrator too.</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "drag-windows",
  name: "Drag windows",
  blurb: "Hold Alt and drag a window from anywhere.",
  icon: Move,
  group: "Windows",
  platforms: ["windows"],
  status: "ready",
  isOn: ({ s }) => s["tool.drag-windows.on"] === "1",
  words: ["move without title bar", "move window", "alt drag", "resize", "grab"],
  Comp: DragScreen,
};
