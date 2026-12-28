import { describe, expect, it } from "vitest";
import { byMicrosoft, does, knownKey, madeBy, meet, NEW_FOR, newSince, oddestFirst, readKnown, reasons, startsWhen, steady, windowsOwn, type Flag, type Maker, type Program, type Starter } from "./running";

const signed = (name: string): Maker => ({ trust: "signed", name });
const prog = (p: Partial<Program>): Program => ({ key: "k", name: "A", file: "a.exe", exe: "C:\\a.exe", pids: [1], app: false, in_windows: false, me: false, maker: signed("X"), flags: [], commands: [], since: 0, added: null, mic: false, camera: false, servers: [], ...p });

describe("words", () => {
  it("never promises or accuses", () => {
    const all: Flag[] = ["pretends", "changed", "untrusted", "unsigned", "temp", "disguised", "hidden", "script"];
    for (const maker of [signed("X"), { trust: "unsigned", name: null } as Maker]) {
      const said = reasons(all, maker);
      expect(said).toHaveLength(all.length);
      for (const s of said) expect(s).not.toMatch(/\b(safe|virus|spyware|malware|dangerous)\b/i);
    }
  });
  it("puts the oddest first", () => {
    expect(oddestFirst([{ name: "A", flags: ["unsigned"] as Flag[] }, { name: "B", flags: ["unsigned", "pretends"] as Flag[] }]).map((x) => x.name)).toEqual(["B", "A"]);
  });
  it("says who made it only as far as it's known", () => {
    expect(madeBy(signed("Google LLC"))).toBe("Google LLC");
    expect(madeBy({ trust: "unsigned", name: "Google LLC" })).toBe("Google LLC, not signed");
    expect(madeBy({ trust: "unsigned", name: null })).toBe("Maker unknown");
  });
  it("trusts Microsoft's name only when signed", () => {
    expect(byMicrosoft(signed("Microsoft Corporation"))).toBe(true);
    expect(byMicrosoft({ trust: "unsigned", name: "Microsoft Corporation" })).toBe(false);
    expect(byMicrosoft(signed("Microsofty Ltd"))).toBe(false);
    const svc = { file: "svchost.exe", in_windows: true, maker: signed("Microsoft Windows") };
    expect(windowsOwn(prog(svc))).toBe(true);
    expect(windowsOwn(prog({ ...svc, flags: ["hidden"] }))).toBe(false);
    expect(does(prog(svc))).toMatch(/services/);
    expect(does(prog({ ...svc, maker: { trust: "unsigned", name: "Microsoft" } }))).toBeNull();
  });
  it("says when a task starts", () => {
    expect(startsWhen({ how: "task", when: ["signin", "boot"] } as Starter)).toBe("When you sign in, when Windows starts");
  });
});

describe("what you know", () => {
  it("asks again for a new reason", () => {
    expect(knownKey("a", ["temp", "unsigned"])).toBe(knownKey("a", ["unsigned", "temp"]));
    expect(knownKey("a", ["unsigned"])).not.toBe(knownKey("a", ["unsigned", "changed"]));
  });
  it("reads a damaged setting as nothing", () => {
    expect(readKnown(undefined)).toEqual([]);
    expect(readKnown("{")).toEqual([]);
    expect(readKnown('["a",1]')).toEqual(["a"]);
  });
});

describe("what's new", () => {
  it("calls nothing new on the first look, then only what turned up", () => {
    const first = meet(null, ["a", "b"], 1000);
    expect(newSince(first, "a", 1000)).toBeNull();
    const next = meet(first, ["a", "c"], 5000);
    expect(newSince(next, "a", 5000)).toBeNull();
    expect(newSince(next, "c", 5000)).toBe(5000);
    expect(newSince(next, "c", 5000 + NEW_FOR)).toBeNull();
    // Switched off for a while and back on: met before.
    expect(newSince(meet(next, ["b"], 9000), "b", 9000)).toBeNull();
  });
  it("doesn't take an update for something new", () => {
    expect(steady("task|\\GoogleUpdaterTaskSystem140.0.7272.0{8E2A-11}")).toBe(steady("task|\\GoogleUpdaterTaskSystem141.0.1.0{9F00-22}"));
    expect(steady("task|\\OneDrive Reporting Task-S-1-5-21-1-2-1001")).toBe("task|\\OneDrive Reporting Task-#");
    expect(steady("service|abc")).toBe("service|abc");
  });
});
