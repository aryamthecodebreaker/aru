import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// A rule missing its closing brace makes the browser drop every rule after
// it, silently (0.3.0 shipped with most tool styles lost that way). Check
// each stylesheet's braces balance and never go below zero.
//
// Balanced isn't enough: a rule left open here and closed far below nests
// everything between, so those rules match nothing (0.3.0 to 0.3.15 lost the
// styles of a dozen tools inside `.fp-card`). These sheets don't use CSS
// nesting, so a rule may only sit at the top level or inside an @-rule.
const dirs = ["src/styles", "src/overlay"];
const sheets = dirs.flatMap((d) => readdirSync(d).filter((f) => f.endsWith(".css")).map((f) => join(d, f)));

describe("stylesheets", () => {
  for (const f of sheets) {
    // Comments go, but keep their line breaks so errors name the right line.
    const text = readFileSync(f, "utf8")
      .replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ""))
      .replace(/"[^"\n]*"|'[^'\n]*'/g, '""');
    it(`${f} has no rule inside another rule`, () => {
      const open: string[] = [];
      let head = "";
      let line = 1;
      for (const ch of text) {
        if (ch === "\n") line++;
        if (ch === "{") {
          const outer = open[open.length - 1];
          if (outer && !outer.startsWith("@")) throw new Error(`${f}:${line} "${head.trim()}" is inside "${outer}"`);
          open.push(head.trim());
          head = "";
        } else if (ch === "}") {
          open.pop();
          head = "";
        } else if (ch === ";") head = "";
        else head += ch;
      }
    });
    it(`${f} has balanced braces`, () => {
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
