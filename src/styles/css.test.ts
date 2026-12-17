import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// A rule missing its closing brace makes the browser drop every rule after
// it, silently (0.3.0 shipped with most tool styles lost that way). Check
// each stylesheet's braces balance and never go below zero.
const dirs = ["src/styles", "src/overlay"];
const sheets = dirs.flatMap((d) => readdirSync(d).filter((f) => f.endsWith(".css")).map((f) => join(d, f)));

describe("stylesheets", () => {
  for (const f of sheets) {
    it(`${f} has balanced braces`, () => {
      const text = readFileSync(f, "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/"[^"\n]*"|'[^'\n]*'/g, '""');
      let depth = 0;
      text.split("\n").forEach((line, i) => {
        for (const ch of line) {
          if (ch === "{") depth++;
          if (ch === "}") depth--;
          if (depth < 0) throw new Error(`${f}:${i + 1} closes a brace that was never opened`);
        }
      });
      expect(depth, `${f} leaves ${depth} rule(s) open`).toBe(0);
    });
  }
});
