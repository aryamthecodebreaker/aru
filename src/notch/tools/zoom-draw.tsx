import { ZoomIn } from "../../ui/icons";
import { IS_MAC } from "../../lib/platform";
import { act, Keys, StartCard, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

// Undo and copy take ⌘ on a Mac. Boxes and arrows are drawn with Ctrl everywhere.
const MOD = IS_MAC ? "⌘" : "Ctrl";

function ZoomScreen({ fail }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("zoom-draw");
  return (
    <div className="sk">
      <StartCard
        status={st.data?.shortcut}
        button={
          <button className="btn primary" onClick={() => void act("zoom-draw", "open", fail)}>
            <ZoomIn /> Zoom now
          </button>
        }
      >
        Zooms into the screen around your pointer and lets you draw on it, for calls, demos and recordings. Colours, undo and copy are on a bar at the top.
      </StartCard>
      <Keys
        rows={[
          [["Scroll"], "or ↑ ↓: zoom in and out"],
          [[MOD, "Z"], "Undo"],
          [["Drag"], "Draw freely"],
          [["E"], "Clear the drawing"],
          [["Shift", "Drag"], "Straight line"],
          [[MOD, "C"], "Copy the picture"],
          [["Ctrl", "Drag"], "Box"],
          [["[", "]"], "Thinner or thicker pen"],
          [["Ctrl", "Shift", "Drag"], "Arrow"],
          [["R", "G", "B", "Y"], "Colours (also O P W K)"],
          [["T"], "Type text"],
          [["Esc"], "or right-click: done"],
        ]}
      />
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "zoom-draw",
  name: "Zoom & draw",
  blurb: "Zoom in and draw on the screen.",
  icon: ZoomIn,
  group: "Screen",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "screen",
  status: "ready",
  words: ["draw on screen", "zoom", "magnify", "annotate", "draw", "presentation", "pen"],
  Comp: ZoomScreen,
};
