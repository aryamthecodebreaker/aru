import type { FontInfo } from "./api";

const WEIGHTS: Record<number, string> = {
  100: "Thin",
  200: "Extra light",
  300: "Light",
  400: "Regular",
  500: "Medium",
  600: "Semibold",
  700: "Bold",
  800: "Extra bold",
  900: "Black",
};

/** 600 -> "Semibold"; odd weights round to the nearest named one. */
export function weightName(w: number): string {
  const r = Math.min(900, Math.max(100, Math.round(w / 100) * 100));
  return WEIGHTS[r];
}

/** "16px · Semibold · Italic" */
export function fontDetail(f: FontInfo): string {
  return [f.px ? `${f.px}px` : null, f.weight ? weightName(f.weight) : null, f.italic ? "Italic" : null].filter(Boolean).join(" · ");
}

/** CSS a designer can paste. Generic families stay unquoted. */
export function fontCss(f: FontInfo): string {
  const generic = ["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui"].includes(f.family.toLowerCase());
  const fam = generic ? f.family : `"${f.family}"`;
  return [`font-family: ${fam};`, f.px ? `font-size: ${f.px}px;` : null, f.weight && f.weight !== 400 ? `font-weight: ${f.weight};` : null, f.italic ? "font-style: italic;" : null]
    .filter(Boolean)
    .join(" ");
}

/** Inline style that draws text in the found font, if this PC has it. */
export function fontStyle(f: FontInfo) {
  return { fontFamily: `"${f.family}", var(--font, system-ui)`, fontWeight: f.weight ?? undefined, fontStyle: f.italic ? "italic" : undefined };
}
