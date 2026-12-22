import { ZoomIn } from "lucide-react";
import { act, ShortcutRow, useStatus, type KeyStatus } from "./screen-kit";
import { IS_MAC } from "../../lib/platform";
import type { ToolCtx, ToolDef } from "./types";

// Undo and copy use Cmd on a Mac (the handler accepts Cmd or Ctrl there). Box and arrow
// drawing check ctrlKey only, so they stay Ctrl on every platform.
const CMD = IS_MAC ? "Cmd" : "Ctrl";

function ZoomScreen({ flash }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("zoom-draw");
  return (
    <div className="sk">
      <p className="muted">Zoom into the screen around your pointer and draw on it. Handy on calls, demos and screen recordings.</p>
      <div className="row">
        <button className="btn" onClick={() => void act("zoom-draw", "open", flash)}>
          <ZoomIn /> Zoom now
        </button>
      </div>
      <ShortcutRow label="Shortcut" status={st.data?.shortcut} />
      <ul className="sk-keys muted">
        <li>Scroll or <kbd>↑</kbd> <kbd>↓</kbd> to zoom; move the pointer to look around</li>
        <li>
          Drag to draw · <kbd>Shift</kbd> line · <kbd>Ctrl</kbd> box · <kbd>Ctrl</kbd>+<kbd>Shift</kbd> arrow · <kbd>T</kbd> type text
        </li>
        <li>
          Colours <kbd>R</kbd> <kbd>G</kbd> <kbd>B</kbd> <kbd>Y</kbd> <kbd>O</kbd> <kbd>P</kbd> <kbd>W</kbd> <kbd>K</kbd> · <kbd>[</kbd> <kbd>]</kbd> pen size
        </li>
        <li>
          <kbd>{CMD}</kbd>+<kbd>Z</kbd> undo · <kbd>E</kbd> clear · <kbd>{CMD}</kbd>+<kbd>C</kbd> copy picture · <kbd>Esc</kbd> or right-click to finish
        </li>
      </ul>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "zoom-draw",
  name: "Zoom & draw",
  blurb: "Zoom into the screen and draw on it for demos and calls.",
  icon: ZoomIn,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["draw on screen", "zoom", "magnify", "annotate", "draw", "presentation", "pen"],
  Comp: ZoomScreen,
};
