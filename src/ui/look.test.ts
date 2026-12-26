import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";
import * as icons from "./icons";
import { ICON_STYLES } from "./look";

const src = (dir: string): string[] => readdirSync(dir, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? src(`${dir}/${f.name}`) : /\.tsx?$/.test(f.name) ? [`${dir}/${f.name}`] : []));

it("draws every icon in every style", async () => {
  for (const { value, load } of ICON_STYLES) {
    if (!load) continue;
    const shapes = (await load()).default;
    expect(Object.keys(icons).filter((n) => !shapes[n]?.length), value).toEqual([]);
  }
});

// An icon straight from Lucide would stay in Aru's own style, whatever is picked.
it("takes icons from ui/icons, not straight from Lucide", () => {
  const own = ["src/ui/icons.ts", "src/ui/styled-icon.tsx", "src/ui/look.test.ts", "src/app/Settings.tsx"];
  expect(src("src").filter((f) => !own.includes(f) && readFileSync(f, "utf8").includes('"lucide-react"'))).toEqual([]);
});
