import { watchSettings } from "../lib/hooks";
import { showShapes, type Shapes } from "./styled-icon";

/** Aru's font and icon style, picked in Settings. Empty or unknown: Aru's own. */
export const FONT_KEY = "look.font";
export const ICONS_KEY = "look.icons";

/** The fonts are in styles/fonts.css, one block per value here. */
export const FONTS = [
  { value: "", label: "Aru's own", hint: "Your system's font" },
  { value: "geist", label: "Geist", hint: "Crisp and modern" },
  { value: "figtree", label: "Figtree", hint: "Round and friendly" },
  { value: "atkinson", label: "Atkinson", hint: "Made to be easy to read" },
] as const;

export const ICON_STYLES: { value: string; label: string; load?: () => Promise<{ default: Shapes }> }[] = [
  { value: "", label: "Aru's own" },
  { value: "thin", label: "Thin", load: () => import("./iconsets/thin") },
  { value: "bold", label: "Bold", load: () => import("./iconsets/bold") },
  { value: "solid", label: "Solid", load: () => import("./iconsets/solid") },
];

let wanted = "";
async function show(font: string, icons: string) {
  const known = FONTS.some((f) => f.value === font) ? font : "";
  if (known) document.documentElement.dataset.font = known;
  else delete document.documentElement.dataset.font;
  wanted = icons;
  const style = ICON_STYLES.find((x) => x.value === icons);
  try {
    const shapes = style?.load ? (await style.load()).default : null;
    // Something else may have been picked while this one loaded.
    if (wanted === icons) showShapes(shapes);
  } catch {
    if (wanted === icons) showShapes(null);
  }
}

// Settings come from Rust a moment after a window opens. The last look is also
// kept here, so the first thing drawn is already right.
const KEPT = "aru.look";

/** Put on the last look, and follow Settings from here on. */
export async function startLook() {
  let kept: string[] = [];
  try {
    kept = JSON.parse(localStorage.getItem(KEPT) ?? "[]") as string[];
  } catch {
    // Nothing kept: Aru's own look until Settings answers.
  }
  let last = JSON.stringify([kept[0] ?? "", kept[1] ?? ""]);
  const ready = show(kept[0] ?? "", kept[1] ?? "");
  watchSettings((s) => {
    const next = [s[FONT_KEY] ?? "", s[ICONS_KEY] ?? ""] as const;
    if (JSON.stringify(next) === last) return;
    last = JSON.stringify(next);
    void show(...next);
    try {
      localStorage.setItem(KEPT, last);
    } catch {
      // The look still changes; only the next start draws Aru's own first.
    }
  });
  await ready;
}
