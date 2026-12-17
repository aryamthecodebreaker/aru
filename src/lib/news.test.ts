import { describe, expect, it } from "vitest";
import { ago, newsView, type NewsSource, type NewsStory } from "./news";

const NOW = 2_000_000_000;
const src = (url: string, local = false): NewsSource => ({ url, title: url, local });
const story = (id: string, source: string, kind: NewsStory["kind"], age: number): NewsStory => ({ id, source, title: id, link: `https://example.com/${id}`, published: NOW - age, kind, seen_at: NOW - age });

describe("newsView", () => {
  it("leads with fresh breaking and cool stories, then local", () => {
    const sources = [src("a"), src("town", true)];
    const stories = [story("b1", "a", "breaking", 600), story("c1", "a", "cool", 3600), story("old", "a", "breaking", 2 * 86_400), story("l1", "town", "other", 100), story("g1", "a", "other", 50)];
    const v = newsView({ sources, stories }, NOW);
    expect(v.worth.map((s) => s.id)).toEqual(["b1", "c1"]);
    expect(v.restTitle).toBe("Local");
    expect(v.rest.map((s) => s.id)).toEqual(["l1"]);
  });

  it("shows the latest from all sources when none is local", () => {
    const v = newsView({ sources: [src("a")], stories: [story("g1", "a", "other", 50), story("g2", "a", "other", 10)] }, NOW);
    expect(v.restTitle).toBe("Latest from your sources");
    expect(v.rest.map((s) => s.id)).toEqual(["g2", "g1"]);
  });

  it("never shows stories from a source that was removed", () => {
    const v = newsView({ sources: [], stories: [story("x", "gone", "breaking", 10)] }, NOW);
    expect(v.worth).toEqual([]);
    expect(v.rest).toEqual([]);
  });

  it("does not repeat a worth-a-look story in the second list", () => {
    const v = newsView({ sources: [src("t", true)], stories: [story("b", "t", "breaking", 10)] }, NOW);
    expect(v.worth.map((s) => s.id)).toEqual(["b"]);
    expect(v.rest).toEqual([]);
  });
});

describe("ago", () => {
  it("reads short", () => {
    expect(ago(NOW - 5, NOW)).toBe("just now");
    expect(ago(NOW - 600, NOW)).toBe("10 min ago");
    expect(ago(NOW - 7200, NOW)).toBe("2 h ago");
    expect(ago(NOW - 3 * 86_400, NOW)).toBe("3 d ago");
  });
});
