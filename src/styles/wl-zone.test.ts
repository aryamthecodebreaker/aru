import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// The hovered Window Layouts zone sets a text colour from a custom property.
// If that property is defined nowhere, the text inherits the light body ink
// on the bright amber fill and becomes hard to read (issue #233).
describe("window layout zone hover", () => {
  it("uses a text colour that is defined in base.css", () => {
    const panels = readFileSync("src/styles/panels.css", "utf8");
    const base = readFileSync("src/styles/base.css", "utf8");
    const rule = panels.match(/\.wl-zone\.big:hover\s*\{([^}]*)\}/);
    expect(rule, "panels.css has a .wl-zone.big:hover rule").not.toBeNull();
    const color = rule![1].match(/(?:^|;|\s)color:\s*var\((--[\w-]+)\)/);
    expect(color, "the hover rule sets color from a var()").not.toBeNull();
    const token = color![1];
    const defined = new RegExp(`${token}\\s*:`).test(base);
    expect(defined, `hover colour ${token} is defined in base.css`).toBe(true);
  });
});
