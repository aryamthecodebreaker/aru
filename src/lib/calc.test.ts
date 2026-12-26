import { describe, expect, it } from "vitest";
import { calc, formatCalc } from "./calc";
import { fuzzy, parseDuration, parseTimer } from "./fuzzy";

describe("calc", () => {
  it("does arithmetic with precedence and brackets", () => {
    expect(calc("2+3*4")).toBe(14);
    expect(calc("(2+3)*4")).toBe(20);
    expect(calc("2^10")).toBe(1024);
    expect(calc("-2^2")).toBe(-4);
    expect(calc("10/4")).toBe(2.5);
    expect(calc("= 7 - 10")).toBe(-3);
  });
  it("distinguishes percentages before multiplication or division from modulo", () => {
    expect(calc("20% * 50")).toBe(10);
    expect(calc("20% / 4")).toBe(0.05);
    expect(calc("10 % 3")).toBe(1);
    expect(calc("100 - 20%")).toBe(80);
  });
  it.each([
    ["100 / 20%", 500],
    ["100 + 2 * 50%", 101],
    ["100 + 10 * 20%", 102],
    ["100 - 10 * 20%", 98],
    ["200 - 100 / 20%", -300],
    ["20% ^ 2", 0.04],
    ["2 ^ 20%", 2 ** 0.2],
  ])("binds a percentage to its operand in %s", (input, expected) => {
    expect(calc(input)).not.toBeNull();
    expect(calc(input)).toBeCloseTo(expected);
  });
  it("keeps standalone percentages relative and retains modulo", () => {
    expect(calc("100 + 20%")).toBe(120);
    expect(calc("100 - 20%")).toBe(80);
    expect(calc("100 + (-5)%")).toBe(95);
    expect(calc("100 + (20%)")).toBeCloseTo(100.2);
    expect(calc("10 % (2 + 1)")).toBe(1);
    expect(calc("20% * 50")).toBe(10);
  });
  it("reads friendly input", () => {
    expect(calc("12,500 * 2")).toBe(25000);
    expect(calc("3 x 4")).toBe(12);
    expect(calc("3×4")).toBe(12);
    expect(calc("200 * 15%")).toBe(30);
    expect(calc("sqrt(16) + pi")).toBeCloseTo(4 + Math.PI);
  });
  it("reads the typographic minus (U+2212) and en dash as subtraction", () => {
    expect(calc("−5+2")).toBe(-3);
    expect(calc("10 – 4")).toBe(6);
  });
  it("calculates inverse trigonometry in radians", () => {
    expect(calc("asin(1)")).toBeCloseTo(Math.PI / 2);
    expect(calc("acos(-1)")).toBeCloseTo(Math.PI);
    expect(calc("atan(1)")).toBeCloseTo(Math.PI / 4);
  });
  it("supports exp, log2 and cbrt in expressions", () => {
    expect(calc("exp(1)")).toBeCloseTo(Math.E);
    expect(calc("LOG2(8) + cbrt(-27)")).toBe(0);
    expect(calc("log2(exp(0))")).toBe(0);
    expect(calc("log(100) + ln(e)")).toBeCloseTo(3);
  });
  it("rejects out-of-domain results and malformed function names or calls", () => {
    for (const input of ["asin(2)", "acos(-2)", "log2(0)", "log2(-1)", "exp(1000)", "log22(8)", "log2", "log2()"]) {
      expect(calc(input), input).toBeNull();
    }
  });
  it("ignores things that aren't sums", () => {
    expect(calc("42")).toBeNull();
    expect(calc("spotify")).toBeNull();
    expect(calc("2+")).toBeNull();
    expect(calc("(1+2")).toBeNull();
    expect(calc("1/0")).toBeNull();
    expect(calc("alert(1)")).toBeNull();
  });
  it("formats without float noise", () => {
    expect(formatCalc(0.1 + 0.2)).toBe("0.3");
    expect(formatCalc(25000)).toBe("25,000");
    expect(formatCalc(1 / 3)).toBe("0.3333333333");
  });
  it("snaps float noise from trig to zero but keeps real small numbers", () => {
    expect(calc("sin(pi)")).toBe(0);
    expect(calc("cos(pi/2)")).toBe(0);
    expect(calc("tan(pi)")).toBe(0);
    expect(formatCalc(calc("sin(pi)")!)).toBe("0");
    expect(formatCalc(calc("0.0000001*1")!)).toBe("1.000000e-7");
    expect(calc("10000000000000 + 0.5 - 10000000000000")).toBe(0.5);
    expect(calc("1000000*sin(100*pi)")).toBe(0);
    expect(calc("sin(pi/6) - 0.5")).toBe(0);
    expect(calc("sin(30)/10000000")).toBeCloseTo(-9.88031624e-8, 15);
    expect(calc("sin(0.000000001)^2")).toBeCloseTo(1e-18, 24);
  });
  it("handles non-finite results and negative zero", () => {
    expect(formatCalc(NaN)).toBe("--");
    expect(formatCalc(Infinity)).toBe("--");
    expect(formatCalc(-Infinity)).toBe("--");
    expect(formatCalc(-0)).toBe("0");
  });
});

describe("fuzzy", () => {
  it("prefers exact, then prefix, then word, then initials, then letters", () => {
    const s = (q: string, t: string) => fuzzy(q, t) ?? -1;
    expect(s("spotify", "Spotify")).toBeGreaterThan(s("spot", "Spotify"));
    expect(s("spot", "Spotify")).toBeGreaterThan(s("code", "Visual Studio Code"));
    expect(s("code", "Visual Studio Code")).toBeGreaterThan(s("vsc", "Visual Studio Code"));
    expect(s("vsc", "Visual Studio Code")).toBeGreaterThan(s("vscd", "Visual Studio Code"));
    expect(fuzzy("zzz", "Spotify")).toBeNull();
    expect(fuzzy("café", "Cafe Menu")).not.toBeNull();
  });
});

describe("durations", () => {
  it("parses common forms", () => {
    expect(parseDuration("25m")).toBe(1500);
    expect(parseDuration("1h30m")).toBe(5400);
    expect(parseDuration("1h 30 min")).toBe(5400);
    expect(parseDuration("90s")).toBe(90);
    expect(parseDuration("1.5h")).toBe(5400);
    expect(parseDuration("tea")).toBeNull();
    expect(parseDuration("25")).toBeNull();
    expect(parseDuration("48h")).toBeNull();
  });
  it("splits a timer from its label", () => {
    expect(parseTimer("timer 10m tea")).toEqual({ secs: 600, label: "tea" });
    expect(parseTimer("25m")).toEqual({ secs: 1500, label: "" });
    expect(parseTimer("5 min for pasta")).toEqual({ secs: 300, label: "pasta" });
    expect(parseTimer("spotify")).toBeNull();
    expect(parseTimer("2 tickets")).toBeNull();
  });
});

describe("command bar extras", () => {
  it("does per cent of", () => {
    expect(calc("15% of 80")).toBe(12);
    expect(calc("50 % of (100+100)")).toBe(100);
    expect(calc("x% of 3")).toBeNull();
  });
  it("takes the label before the duration", () => {
    expect(parseTimer("tea 5m")).toEqual({ secs: 300, label: "tea" });
    expect(parseTimer("boil the pasta 8 min")).toEqual({ secs: 480, label: "boil the pasta" });
    expect(parseTimer("windows 11")).toBeNull();
    expect(parseTimer("chrome")).toBeNull();
  });
});

describe("asked in words", () => {
  it.each([["what is 15% of 80", 12], ["what's 2+2?", 4], ["12*7=", 84], ["2**10", 1024]])("%s", (q, v) => expect(calc(q)).toBe(v));
  it("still ignores plain words", () => expect(calc("what is love")).toBeNull());
});
