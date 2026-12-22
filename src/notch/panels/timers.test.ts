import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

describe("TimersPanel countdown labels", () => {
  it("renders each countdown's label beside its countdown", () => {
    const source = readFileSync(new URL("./timers.tsx", import.meta.url), "utf8");
    expect(source).toMatch(/<Led text=\{clock\(left\(t, now\)\)\} dot=\{4\}[\s\S]*?<span className="faint truncate">[^<]*\bt\.label\b[^<]*<\/span>/);
  });
});
