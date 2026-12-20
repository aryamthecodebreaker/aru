import { fuzzyAny } from "../../lib/fuzzy";
import type { ToolDef } from "./types";

// Exact names first, then phrases, then words in any order. Require a
// word prefix for every token before falling back to loose fuzzy matches.
export function toolScore(query: string, tool: Pick<ToolDef, "name" | "words" | "blurb">, includeBlurb = false) {
  const text = query.trim().toLowerCase().replace(/\s+/g, " ");
  if (!text) return 0;
  if (text === tool.name.toLowerCase()) return 1020;
  const fields = [tool.name, ...(tool.words ?? [])];
  if (includeBlurb) fields.push(tool.blurb);
  const direct = fuzzyAny(text, fields);
  if (direct != null && direct >= 450) return direct;
  const tokens = text.split(" ");
  if (tokens.length > 1 && tokens.length <= 8 && tokens.every((t) => t.length >= 2)) {
    const words = fields.join(" ").toLowerCase().split(/[^a-z0-9]+/);
    if (tokens.every((t) => words.some((w) => w.startsWith(t)))) return 420;
  }
  return direct;
}
