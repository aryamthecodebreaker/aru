import { fuzzyWords } from "../../lib/fuzzy";
import type { ToolDef } from "./types";

// Exact names first, then phrases, then words in any order, then guesses.
export function toolScore(query: string, tool: Pick<ToolDef, "name" | "words" | "blurb">, includeBlurb = false) {
  const text = query.trim().toLowerCase().replace(/\s+/g, " ");
  if (!text) return 0;
  if (text === tool.name.toLowerCase()) return 1020;
  const fields = [tool.name, ...(tool.words ?? [])];
  if (includeBlurb) fields.push(tool.blurb);
  return fuzzyWords(text, fields);
}
