import { Ruler } from "lucide-react";
import { IS_MAC } from "../../lib/platform";
import { act, ShortcutRow, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

function RulerScreen({ flash }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("screen-ruler");
  return (
    <div className="sk">
      <p className="muted">
        Freezes the screen under your pointer. Point at anything to see the gap to the nearest edges, or drag a box. Click to copy the size. Esc when done.
      </p>
      <div className="row">
        <button className="btn" onClick={() => void act("screen-ruler", "open", flash)}>
          <Ruler /> Measure now
        </button>
      </div>
      <ShortcutRow label="Shortcut" status={st.data?.shortcut} />
      <ul className="sk-keys muted">
        <li>
          <kbd>1</kbd> gaps both ways · <kbd>2</kbd> across · <kbd>3</kbd> down · <kbd>4</kbd> box
        </li>
        <li>
          <kbd>+</kbd> / <kbd>−</kbd> make edge finding more or less fussy
        </li>
        <li>{IS_MAC ? "Sizes are in points (what CSS and design apps use). Needs Screen Recording permission." : "Sizes are in real screen pixels."}</li>
      </ul>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "screen-ruler",
  name: "Screen ruler",
  blurb: "Measure distances and edges on screen in pixels.",
  icon: Ruler,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["measure pixels", "measure", "pixels", "ruler", "distance", "spacing"],
  Comp: RulerScreen,
};
