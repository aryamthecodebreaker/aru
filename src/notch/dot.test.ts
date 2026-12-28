import { describe, expect, it } from "vitest";
import { columns } from "../lib/ledfont";
import { DOT_SAYS, dotMood, dotSteps, STAGE, STAR_EVERY, type DotInput, type Mood } from "./dot";
import { rotation, withDot } from "./ticker";

const width = (t: string) => columns(t).length;
const base: DotInput = { now: new Date(2026, 5, 3, 14, 0).getTime(), visit: 1, stats: null, agents: [], media: null, timers: [], events: [], weather: null };
const moods = Object.keys(DOT_SAYS) as Mood[];

describe("Dot", () => {
  it("never outgrows its stage, so the pill never crawls or jumps", () => {
    for (const m of moods) for (const s of dotSteps(m, width)) expect(`${m} ${width(s)}`).toBe(`${m} ${STAGE}`);
  });

  it("stops within its turn (4.5 s, 170 ms a step)", () => {
    for (const m of moods) expect(dotSteps(m, width).length * 170).toBeLessThan(4000);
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

  it("stays away while an agent waits, and never comes alone", () => {
    const items = [{ key: "time" as const, text: "14:00" }];
    expect(withDot(items, true, false).map((i) => i.key)).toEqual(["time", "dot"]);
    expect(withDot(rotation(items, true), true, true)).toEqual(items);
    expect(withDot([], true, false)).toEqual([]);
    expect(withDot(items, false, false)).toEqual(items);
  });
});
