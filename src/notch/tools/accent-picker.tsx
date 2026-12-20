import { Languages } from "lucide-react";
import { ToggleRow } from "./screen-kit";
import type { ToolDef } from "./types";

const SAMPLE: [string, string][] = [
  ["a", "à á â ä ã å æ"],
  ["e", "è é ê ë ē €"],
  ["n", "ñ ń ň"],
  ["o", "ò ó ô ö õ ø œ"],
  ["u", "ù ú û ü"],
  ["4", "₹ € £ ¥ ¢ $"],
  ["-", "– — − ±"],
];

function AccentScreen() {
  return (
    <div className="sk">
      <ToggleRow setting="tool.accent-picker.on" label="Accent keys">
        Hold a letter, then tap Space (or ←/→) to pick é, ñ, ü and friends from a strip at the top of the screen. Let go of the letter to type it.
      </ToggleRow>
      <ul className="sk-keys muted">
        {SAMPLE.map(([k, v]) => (
          <li key={k}>
            <kbd>{k.toUpperCase()}</kbd> {v}
          </li>
        ))}
        <li>Hold Shift with the letter for capitals. Esc cancels.</li>
      </ul>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools". Macs have this built in
// (press and hold a key), so it's Windows only.
export const tool: ToolDef = {
  id: "accent-picker",
  name: "Accent keys",
  blurb: "Hold a letter and tap Space to type é, ñ, ü and more.",
  icon: Languages,
  platforms: ["windows"],
  status: "ready",
  words: ["type accented letters", "accent", "diacritic", "umlaut", "special characters", "rupee"],
  Comp: AccentScreen,
};
