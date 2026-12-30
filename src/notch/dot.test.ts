import { describe, expect, it } from "vitest";
import { columns } from "../lib/ledfont";
import { DOT_SAYS, dotSays, dotMood, dotSteps, STAGE, STAR_EVERY, type DotInput, type Mood } from "./dot";
import { bodyOf, DOT_DEFAULT, dotLook, PETS, SPEEDS, tidyName, type Pet } from "./dotlook";
import { rotation, withDot } from "./ticker";

const width = (t: string) => columns(t).length;
const base: DotInput = { now: new Date(2026, 5, 3, 14, 0).getTime(), visit: 1, stats: null, agents: [], media: null, timers: [], events: [], weather: null };
const moods = Object.keys(DOT_SAYS) as Mood[];

describe("Dot", () => {
  it("never outgrows its stage, so the pill never crawls or jumps", () => {
    for (const m of moods) for (const s of dotSteps(m, width)) expect(`${m} ${width(s)}`).toBe(`${m} ${STAGE}`);
  });

  it("stops within its turn (4.5 s) at any pace, name and all", () => {
    for (const m of moods) expect(dotSteps(m, width, false, { ...DOT_DEFAULT, name: "Mochi" }).length * SPEEDS.calm).toBeLessThan(4400);
    expect(dotSteps("walk", width, false, { ...DOT_DEFAULT, pet: "crab", name: "Mochi" }).length * SPEEDS.calm).toBeLessThan(4400);
  });

  it("draws every pet in every pose on the same 9 by 7 lights", () => {
    for (const pet of [...Object.keys(PETS), "own"] as Pet[]) {
      const seen = Object.values(bodyOf({ ...DOT_DEFAULT, pet })).map((l) => columns(l));
      for (const cols of seen) expect([pet, cols.length, cols.every((c) => c.length === 7)]).toEqual([pet, 9, true]);
    }
  });

  it("says its name on a walk, and a wide one never moves the sign", () => {
    const steps = (name: string) => dotSteps("walk", width, false, { ...DOT_DEFAULT, name });
    expect(steps("Mochi").slice(-1)[0]).toContain("MOCHI");
    for (const name of ["WWWWWWWW", "日本語日本語日本"]) expect(steps(name).every((s) => width(s) === STAGE)).toBe(true);
    expect(tidyName("  a\n\uE001b\u0000longer name")).toBe("a b long");
  });

  it("gives the crab a beach ball on a walk, in the same frame", () => {
    const crab = { ...DOT_DEFAULT, pet: "crab" as const };
    const steps = dotSteps("walk", width, false, crab);
    expect(steps.every((s) => width(s) === STAGE)).toBe(true);
    expect(steps.slice(-1)[0]).toContain("\uE00E");
    expect(dotSteps("walk", width).join("")).not.toContain("\uE00E");
    expect(dotSays("walk", { ...crab, name: "Mochi" })).toBe("Mochi is playing with a beach ball");
  });

  it("reads saved choices, and falls back for anything odd", () => {
    expect(dotLook(undefined)).toEqual(DOT_DEFAULT);
    for (const bad of ["{", "null", "[]", '"x"', '{"pet":"toString","color":"url(x)","every":0,"speed":"constructor","off":7,"own":["#"],"name":4}']) expect(dotLook(bad)).toEqual(DOT_DEFAULT);
    expect(dotLook('{"name":"Mochi","pet":"crab","color":"rainbow","every":3,"off":["rain"]}')).toMatchObject({ name: "Mochi", pet: "crab", color: "rainbow", every: 3, off: ["rain"] });
  });

  it("goes for a walk instead of a moment that's switched off", () => {
    expect(dotMood({ ...base, off: ["music"], media: { playing: true } as DotInput["media"] })).toBe("walk");
    expect(dotMood({ ...base, off: ["night"], now: new Date(2026, 5, 3, 2).getTime() })).toBe("walk");
  });

  it("holds one picture when asked to be still", () => {
    for (const m of moods) expect(dotSteps(m, width, true)).toEqual(dotSteps(m, width).slice(-1));
  });

  it("does what fits the moment", () => {
    const stats = (battery: number, charging: boolean, cpu = 5) => ({ battery, charging, cpu }) as DotInput["stats"];
    expect(dotMood(base)).toBe("walk");
    expect(dotMood({ ...base, resting: true })).toBe("nap");
    expect(dotMood({ ...base, now: new Date(2026, 5, 3, 2).getTime() })).toBe("nap");
    expect(dotMood({ ...base, stats: stats(12, false) })).toBe("hungry");
    expect(dotMood({ ...base, stats: stats(12, true) })).toBe("eating");
    expect(dotMood({ ...base, stats: stats(80, false, 97) })).toBe("hot");
    expect(dotMood({ ...base, now: new Date(2027, 0, 1, 9).getTime() })).toBe("newyear");
    expect(dotMood({ ...base, media: { playing: true } as DotInput["media"] })).toBe("dancing");
    expect(dotMood({ ...base, weather: { code: 61 } as DotInput["weather"] })).toBe("rain");
    expect(dotMood({ ...base, weather: { code: 71 } as DotInput["weather"] })).toBe("walk");
    expect(dotMood({ ...base, visit: STAR_EVERY })).toBe("star");
  });

  it("reacts to agents: paws for one that waits, cheers one that's done, dozes when none works", () => {
    const agent = (state: string, ago: number, note: string | null = null) => ({ state, note, since: base.now / 1000 - ago }) as DotInput["agents"][number];
    expect(dotMood({ ...base, agents: [agent("working", 5), agent("waiting", 5)] })).toBe("asking");
    expect(dotMood({ ...base, agents: [agent("done", 5), agent("working", 5)] })).toBe("proud");
    expect(dotMood({ ...base, agents: [agent("done", 5, "Stopped")] })).toBe("walk");
    expect(dotMood({ ...base, agents: [agent("done", 60)] })).toBe("walk");
    expect(dotMood({ ...base, agents: [agent("done", 700), agent("ready", 900)] })).toBe("dozing");
    expect(dotMood({ ...base, agents: [agent("done", 700), agent("working", 900)] })).toBe("working");
    expect(dotMood({ ...base, off: ["asking", "finished", "quiet"], agents: [agent("waiting", 5), agent("done", 5)] })).toBe("walk");
  });

  it("paws right after the line that says who needs you", () => {
    const items = rotation([{ key: "time", text: "14:00" }, { key: "agents", text: "SHOP NEEDS YOU" }, { key: "cpu", text: "CPU 5%" }], true);
    expect(withDot(items, true, true, true).map((i) => i.key)).toEqual(["agents", "dot", "agents", "time", "agents", "cpu"]);
  });

  it("stays away while an agent waits, and never comes alone", () => {
    const items = [{ key: "time" as const, text: "14:00" }];
    expect(withDot(items, true, false).map((i) => i.key)).toEqual(["time", "dot"]);
    expect(withDot(rotation(items, true), true, true)).toEqual(items);
    expect(withDot([], true, false)).toEqual([]);
    expect(withDot(items, false, false)).toEqual(items);
  });
});
