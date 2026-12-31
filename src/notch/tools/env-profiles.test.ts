import { describe, expect, it } from "vitest";
import { profileVars, toggleProfile, type Env, type Profile, type Var } from "./env-profiles";

const v = (name: string, value: string): Var => ({ name, value, expand: false });
const profile = (name: string, vars: Record<string, string>): Profile => ({ name, on: false, vars: Object.entries(vars).map(([name, value]) => ({ name, value })) });

/** A pretend PC. `fails` lists variables Windows refuses to change. */
function pc(start: Var[], profiles: Profile[]) {
  const s = { vars: start, profiles, fails: [] as string[], asked: [] as unknown[], no: false };
  const env: Env = {
    list: async () => s.vars,
    put: async (name, x) => {
      if (s.fails.includes(name)) throw new Error(`refused ${name}`);
      s.vars = [...s.vars.filter((y) => y.name !== name), ...(x ? [x] : [])];
    },
    save: async (all) => void (s.profiles = all),
    ask: async (changes) => {
      if (s.no) throw new Error("Cancelled");
      s.asked.push(changes);
    },
  };
  const value = (name: string) => s.vars.find((x) => x.name === name)?.value;
  return { s, value, toggle: (i: number) => toggleProfile(s.profiles, i, env) };
}

describe("environment profiles", () => {
  it("puts your own value back after switching between two profiles that share it", async () => {
    const c = pc([v("JAVA_HOME", "mine")], [profile("A", { JAVA_HOME: "a", ONLY_A: "1" }), profile("B", { JAVA_HOME: "b" })]);
    await c.toggle(0);
    await c.toggle(1);
    expect(c.value("JAVA_HOME")).toBe("b");
    expect(c.value("ONLY_A")).toBeUndefined();
    expect(c.s.profiles.map((p) => p.on)).toEqual([false, true]);
    await c.toggle(1);
    expect(c.value("JAVA_HOME")).toBe("mine");
  });

  it("asks once about all of it, and changes nothing after a no", async () => {
    const c = pc([v("ONE", "mine")], [profile("A", { ONE: "a", TWO: "a" }), profile("B", { ONE: "b" })]);
    await c.toggle(0);
    await c.toggle(1);
    expect(c.s.asked).toEqual([
      [["ONE", "a"], ["TWO", "a"]],
      [["ONE", "mine"], ["TWO", null], ["ONE", "b"]],
    ]);
    c.s.no = true;
    await expect(c.toggle(1)).rejects.toThrow("Cancelled");
    expect(c.value("ONE")).toBe("b");
    expect(c.s.profiles[1].on).toBe(true);
  });

  it("undoes a switch that fails halfway", async () => {
    const c = pc([v("ONE", "mine")], [profile("A", { ONE: "a", TWO: "a" })]);
    c.s.fails = ["TWO"];
    // TWO can't be put back either here, so the values stay remembered.
    await expect(c.toggle(0)).rejects.toThrow("refused TWO");
    expect(c.value("ONE")).toBe("mine");
    expect(c.s.profiles[0]).toMatchObject({ on: true, saved: [v("ONE", "mine"), null] });
    c.s.fails = [];
    await c.toggle(0);
    expect(c.s.profiles[0].on).toBe(false);
    expect(c.value("ONE")).toBe("mine");
  });

  it("keeps the saved values when switching off fails", async () => {
    const c = pc([v("ONE", "mine"), v("TWO", "mine too")], [profile("A", { ONE: "a", TWO: "a" }), profile("B", { ONE: "b" })]);
    await c.toggle(0);
    c.s.fails = ["ONE"];
    await expect(c.toggle(1)).rejects.toThrow("refused ONE");
    expect(c.value("TWO")).toBe("mine too");
    expect(c.s.profiles[0]).toMatchObject({ on: true, saved: [v("ONE", "mine"), v("TWO", "mine too")] });
    expect(c.s.profiles[1].on).toBe(false);
  });
});

describe("profileVars", () => {
  it("reads every line, or says which one it can't", () => {
    expect(profileVars("# java\nFIRST=1\n\n SECOND = a=b \n")).toEqual({ vars: [{ name: "FIRST", value: "1" }, { name: "SECOND", value: "a=b" }] });
    expect(profileVars("FIRST=1\nSECOND 2\nTHIRD=3").bad).toEqual({ line: 2, text: "SECOND 2" });
  });
});
