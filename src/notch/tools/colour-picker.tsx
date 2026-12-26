import { Pipette } from "../../ui/icons";
import type { ToolDef } from "./types";

/** The colour picked last. */
function LastColour({ recent }: { recent: string | undefined }) {
  const hex = /#[0-9a-f]{6}/i.exec(recent ?? "")?.[0];
  return hex ? <i className="tool-swatch" style={{ background: hex }} title={`Last picked: ${hex}`} /> : null;
}

// Already in Aru before the Tools panel: this tile opens it.
export const tool: ToolDef = {
  id: "colour-picker",
  name: "Colour picker",
  blurb: "Pick a colour from anywhere on screen.",
  icon: Pipette,
  group: "Screen",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "screen",
  status: "ready",
  mark: ({ s }) => <LastColour recent={s["color.recent"]} />,
  run: (ctx) => ctx.pickColor(),
  words: ["sample screen color", "color picker", "eyedropper", "hex"],
};
