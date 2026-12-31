import { describe, expect, it } from "vitest";
import { eventDescriptionText, meetingUrl, savedLinkUrl, splitLinks } from "./links";

describe("links", () => {
  it("splits text around urls and drops trailing punctuation", () => {
    expect(splitLinks("Join: https://meet.google.com/abc-defg-hij. Thanks")).toEqual([
      { text: "Join: " },
      { text: "https://meet.google.com/abc-defg-hij", url: "https://meet.google.com/abc-defg-hij" },
      { text: ". Thanks" },
    ]);
    expect(splitLinks("no links")).toEqual([{ text: "no links" }]);
    expect(splitLinks("Join: https://example.com/a] rest")).toEqual([
      { text: "Join: " },
      { text: "https://example.com/a", url: "https://example.com/a" },
      { text: "] rest" },
    ]);
    expect(splitLinks("Check https://example.com/foo’s")).toEqual([
      { text: "Check " },
      { text: "https://example.com/foo", url: "https://example.com/foo" },
      { text: "’s" },
    ]);
  });

  it("keeps balanced brackets inside a link and links bare www addresses", () => {
    expect(splitLinks("Read https://en.wikipedia.org/wiki/Mercury_(planet) today")).toEqual([
      { text: "Read " },
      { text: "https://en.wikipedia.org/wiki/Mercury_(planet)", url: "https://en.wikipedia.org/wiki/Mercury_(planet)" },
      { text: " today" },
    ]);
    expect(splitLinks("(see https://a.com/x)")).toEqual([
      { text: "(see " },
      { text: "https://a.com/x", url: "https://a.com/x" },
      { text: ")" },
    ]);
    expect(splitLinks("Docs: www.a.com.")).toEqual([
      { text: "Docs: " },
      { text: "www.a.com", url: "https://www.a.com" },
      { text: "." },
    ]);
  });

  it("leaves www without an address alone", () => {
    for (const text of ["www...", "say www. then"]) expect(splitLinks(text)).toEqual([{ text }]);
  });

  it("finds a meeting link in any field", () => {
    expect(meetingUrl({ meet: "", location: "https://us02web.zoom.us/j/123" })).toBe("https://us02web.zoom.us/j/123");
    expect(meetingUrl({ title: "Class https://meet.google.com/hzr-abcd-xyz" })).toBe("https://meet.google.com/hzr-abcd-xyz");
    expect(meetingUrl({ description: '<a href="https://teams.microsoft.com/l/meetup-join/x">Join</a>' })).toBe("https://teams.microsoft.com/l/meetup-join/x");
    expect(meetingUrl({ meet: "https://meet.google.com/own", location: "https://zoom.us/j/1" })).toBe("https://meet.google.com/own");
    expect(meetingUrl({ location: "Online - link changes each class", description: "https://example.com/doc" })).toBe("");
  });

  it("strips calendar HTML and decodes entities", () => {
    expect(eventDescriptionText('<p>Tom &amp; Jerry</p><br><a href="https://x.test">Join</a>')).toBe(" Tom & Jerry \n https://x.test Join ");
    expect(eventDescriptionText("<a href='https://x.test/?a=1&amp;b=2'>Join</a>")).toBe(" https://x.test/?a=1&b=2 Join ");
    expect(eventDescriptionText("&quot;Hi&quot; &#39;there&#39;&nbsp;&amp; &lt;3")).toBe('"Hi" \'there\' & <3');
  });
});

describe("links people really paste", () => {
  const urls = (t: string) => splitLinks(t).flatMap((p) => p.url ?? []);

  it("keeps brackets and apostrophes that belong to the address", () => {
    for (const u of ["http://[::1]:8080/room", "https://example.org/a?q[]=1", "https://example.org/O'Connor", "https://example.org/a(b(c)d)"]) expect(urls(u)).toEqual([u]);
    expect(urls("www.example.com/path。")).toEqual(["https://www.example.com/path"]);
    expect(urls("'https://a.com' and https://b.com's, [https://c.com] (https://d.com/(x")).toEqual(["https://a.com", "https://b.com", "https://c.com", "https://d.com/"]);
  });

  it("picks the call over other pages of the same service", () => {
    const meet = "https://meet.google.com/abc-defg-hij";
    expect(meetingUrl({ description: `See https://meet.google.com/about/ or join ${meet}` })).toBe(meet);
    expect(meetingUrl({ location: "https://teams.microsoft.com/", description: "https://zoom.us/j/123456789" })).toBe("https://zoom.us/j/123456789");
    expect(meetingUrl({ description: '<a href="https://zoom.us/j/123456789?x=1&amp;pwd=abc">Join</a>' })).toBe("https://zoom.us/j/123456789?x=1&pwd=abc");
  });

  it("saves a saved link's parsed address, so a space is never kept raw", () => {
    expect(savedLinkUrl("example.com/my notes")).toBe("https://example.com/my%20notes");
    expect(savedLinkUrl("docs.example.com/search?q=hello world")).toBe("https://docs.example.com/search?q=hello%20world");
    expect(savedLinkUrl("  example.com  ")).toBe("https://example.com/");
    expect(savedLinkUrl("nope nope")).toBeNull();
  });

  it("reads tags as tags and the rest as words", () => {
    expect(eventDescriptionText("Budget < 50 and seats > 5")).toBe("Budget < 50 and seats > 5");
    expect(eventDescriptionText("<a href = 'https://example.org'>Visit</a>")).toContain("https://example.org");
    expect(eventDescriptionText("<a href='https://example.org' data-href='backup'>Visit</a>")).toBe(" https://example.org Visit ");
    expect(eventDescriptionText("A &constructor; B")).toBe("A &constructor; B");
  });
});
