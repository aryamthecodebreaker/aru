import { Ruler } from "../../ui/icons";
import { IS_MAC } from "../../lib/platform";
import { act, Keys, StartCard, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

function RulerScreen({ fail }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("screen-ruler");
  return (
    <div className="sk">
      <StartCard
        status={st.data?.shortcut}
        button={
          <button className="btn primary" onClick={() => void act("screen-ruler", "open", fail)}>
            <Ruler /> Measure now
          </button>
        }
      >
        Freezes the screen, then measures the gap around whatever you point at. Click to copy the size.
      </StartCard>
      <Keys
        rows={[
          [["1"], "Gaps both ways"],
          [["4"], "Drag a box"],
          [["2"], "Gap across only"],
          [["+", "−"], "or scroll: find edges more or less easily"],
          [["3"], "Gap down only"],
          [["Esc"], "Done"],
        ]}
      />
      <p className="faint">{IS_MAC ? "Sizes are in points (what CSS and design apps use). Needs Screen Recording permission." : "Sizes are in real screen pixels."}</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "screen-ruler",
  name: "Screen ruler",
  blurb: "Measure anything on screen in pixels.",
  icon: Ruler,
  group: "Screen",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "screen",
  status: "ready",
  words: ["measure pixels", "measure", "pixels", "ruler", "distance", "spacing"],
  Comp: RulerScreen,
};
