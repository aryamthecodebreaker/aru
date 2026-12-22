import { Languages } from "lucide-react";
import { api } from "../../lib/api";
import { ToggleRow } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

// The common ones from screen_kit/accents.rs, most used first.
const SAMPLE: [string, string][] = [
  ["a", "àáâäãåæ"],
  ["e", "èéêëēę€"],
  ["i", "ìíîïīı"],
  ["o", "òóôöõøœ"],
  ["u", "ùúûüūů"],
  ["c", "çćč©"],
  ["n", "ñńňņ"],
  ["s", "ßśšş§"],
  ["4", "₹€£¥¢"],
  ["-", "–—−±"],
  ["/", "¿÷"],
  ["0", "°∅"],
];

function AccentScreen({ flash, fail }: ToolCtx) {
  const copy = (c: string) => void api.clipCopy(c).then(() => flash(`Copied ${c}`), fail);
  return (
    <div className="sk">
      <div className="sk-card">
        <ToggleRow setting="tool.accent-picker.on" label="Accent keys">
          Hold a letter and tap <kbd>Space</kbd> until the one you want is lit, then let go. <kbd>Shift</kbd> gives capitals, <kbd>Esc</kbd> cancels.
        </ToggleRow>
      </div>
      <div className="accents">
        {SAMPLE.map(([k, list]) => (
          <div key={k}>
            <kbd>{k.toUpperCase()}</kbd>
            {[...list].map((c) => (
              <button key={c} onClick={() => copy(c)} title={`Copy ${c}`}>
                {c}
              </button>
            ))}
          </div>
        ))}
      </div>
      <p className="faint">Need just one? Click it to copy.</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools". Macs have this built in
// (press and hold a key), so it's Windows only.
export const tool: ToolDef = {
  id: "accent-picker",
  name: "Accent keys",
  blurb: "Hold a letter, tap Space for é, ñ, ü.",
  icon: Languages,
  group: "Text",
  platforms: ["windows"],
  status: "ready",
  isOn: ({ s }) => s["tool.accent-picker.on"] === "1",
  words: ["type accented letters", "accent", "diacritic", "umlaut", "special characters", "rupee"],
  Comp: AccentScreen,
};
