/** Switching environment-variable profiles on and off. Your own values are
 *  remembered before anything is changed, and forgotten only once every one
 *  of them is back. */

import { OS } from "../../lib/platform";

export type Var = { name: string; value: string; expand: boolean };
/** A named set of your variables, switched on and off together. `saved` holds what was there before. */
export type Profile = { name: string; vars: { name: string; value: string }[]; on: boolean; saved?: (Var | null)[] };

/** The variables typed as NAME=value lines. Empty lines and # notes are
 *  skipped; `bad` is the first line that is none of these. */
export function profileVars(text: string): { vars: Profile["vars"]; bad?: { line: number; text: string } } {
  const vars: Profile["vars"] = [];
  for (const [i, raw] of text.split(/\r?\n/).entries()) {
    const l = raw.trim();
    if (!l || l.startsWith("#")) continue;
    const at = l.indexOf("=");
    if (at < 1) return { vars, bad: { line: i + 1, text: l } };
    vars.push({ name: l.slice(0, at).trim(), value: l.slice(at + 1).trim() });
  }
  return { vars };
}

/** What a switch needs from the PC. Each call rejects when it fails. */
export type Env = {
  list: () => Promise<Var[]>;
  /** Set one of your variables, or remove it (null). */
  put: (name: string, v: Var | null) => Promise<void>;
  save: (all: Profile[]) => Promise<void>;
  /** Ask about everything a switch will change, before it starts. Rejects on Cancel. */
  ask: (changes: [name: string, value: string | null][]) => Promise<void>;
};

export const expandOf = (value: string, was?: boolean) => !!was || (value.match(/%/g)?.length ?? 0) >= 2;

/** Windows doesn't care about capitals in a name. Linux and macOS do: http_proxy and HTTP_PROXY are two. */
export const sameName = (a: string, b: string) => (OS === "windows" ? a.toLowerCase() === b.toLowerCase() : a === b);
const replace = (all: Profile[], i: number, p: Partial<Profile>) => all.map((x, j) => (j === i ? { ...x, ...p } : x));

/** Put back what was there before. Tries every variable, then reports the first that failed. */
async function restore(p: Profile, saved: (Var | null)[], put: Env["put"]) {
  let failed: unknown = null;
  for (const [k, v] of p.vars.entries()) {
    try {
      await put(v.name, saved[k] ?? null);
    } catch (e) {
      failed ??= e;
    }
  }
  if (failed) throw failed;
}

async function off(all: Profile[], i: number, env: Env): Promise<Profile[]> {
  await restore(all[i], all[i].saved ?? [], env.put);
  const next = replace(all, i, { on: false, saved: undefined });
  await env.save(next);
  return next;
}

/** Switch profile `i` on or off. One is on at a time, so the others go off first. */
export async function toggleProfile(all: Profile[], i: number, env: Env): Promise<void> {
  const back = (p: Profile) => p.vars.map((v, k): [string, string | null] => [v.name, p.saved?.[k]?.value ?? null]);
  const goingOff = all.filter((p) => p.on);
  await env.ask([...goingOff.flatMap(back), ...(all[i].on ? [] : all[i].vars.map((v): [string, string] => [v.name, v.value]))]);
  if (all[i].on) return void (await off(all, i, env));
  let next = all;
  for (const [j, p] of all.entries()) if (p.on) next = await off(next, j, env);
  // Read again: the profile that just went off has put your own values back.
  const now = await env.list();
  const p = next[i];
  const saved = p.vars.map((v) => now.find((u) => sameName(u.name, v.name)) ?? null);
  // Saved before the first change, so closing Aru halfway can't lose them.
  await env.save(replace(next, i, { on: true, saved }));
  try {
    for (const v of p.vars) await env.put(v.name, { ...v, expand: OS === "windows" && expandOf(v.value) });
  } catch (e) {
    // All or nothing. If putting back fails too, the profile stays on with your values kept.
    await restore(p, saved, env.put);
    await env.save(next);
    throw e;
  }
}
