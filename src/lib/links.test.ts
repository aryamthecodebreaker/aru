import { describe, expect, it } from "vitest";
import { eventDescriptionText, meetingUrl, splitLinks } from "./links";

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
