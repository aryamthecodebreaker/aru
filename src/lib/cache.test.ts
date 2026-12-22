import { describe, expect, it } from "vitest";
import { createCache } from "./cache";

describe("createCache", () => {
  it("returns what was stored, and undefined for the rest", () => {
    const c = createCache<number>(2);
    c.set("a", 1);
    expect(c.get("a")).toBe(1);
    expect(c.get("b")).toBeUndefined();
  });

  it("drops the entry used longest ago", () => {
    const c = createCache<number>(2);
    c.set("a", 1);
    c.set("b", 2);
    c.get("a");
    c.set("c", 3);
    expect(c.get("b")).toBeUndefined();
    expect(c.get("a")).toBe(1);
    expect(c.get("c")).toBe(3);
  });

  it("replaces an entry without dropping another", () => {
    const c = createCache<number>(2);
    c.set("a", 1);
    c.set("b", 2);
    c.set("b", 3);
    expect(c.get("a")).toBe(1);
    expect(c.get("b")).toBe(3);
  });
});
