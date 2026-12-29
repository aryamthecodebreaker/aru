import { describe, expect, it } from "vitest";
import { calc, evaluate, formatCalc } from "./calc";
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

it("turns a long paste away at once", () => {
  const start = performance.now();
  expect(calc(`a${" ".repeat(100_000)}b`)).toBeNull();
  // Seconds before, a millisecond or so now.
  expect(performance.now() - start).toBeLessThan(200);
});

describe("calculator noise and percentages", () => {
  it("drops only what is noise", () => {
    expect(calc("sin(1000000000000000)")).toBeCloseTo(Math.sin(1e15), 10);
    expect(calc("1000000000000000+0.5-1000000000000000+sin(0)")).toBe(0.5);
    expect(calc("sin(0)+1000000000000000+0.5-1000000000000000")).toBe(0.5);
    for (const zero of ["sin(pi)", "sin(100*pi)", "cos(pi/2)", "sin(pi/6)-0.5", "1000*sin(pi/6)-500", "sin(pi/4)^2-0.5", "sqrt(sin(pi/6))-sqrt(0.5)", "tan(pi/4)-1"]) expect(calc(zero), zero).toBe(0);
  });

  it("takes a percentage of anything, and any kind of space", () => {
    expect(calc("((10+5)*2)% of 80")).toBe(24);
    expect(calc("10% of 50% of 80")).toBeCloseTo(4, 10);
    expect(calc("200 - 10% of 50")).toBe(195);
    expect(calc("2+3\t*4")).toBe(14);
    expect(calc("constructor(5)+1")).toBeNull();
  });
});

describe("advanced sums", () => {
  it.each([
    // The ones that used to offer only a web search.
    ["log10(100)", 2], ["2(3+4)", 14], ["2e3+1", 2001], ["sin(30 deg)", 0.5], ["3 squared", 9], ["100 choose 2", 4950], ["5!", 120],
    // Scientific notation, and e as a number.
    ["1e3", 1000], ["1.5E-3 * 2", 0.003], ["2e+1", 20], ["2e*3", 6 * Math.E], ["2e^2", 2 * Math.E ** 2],
    // A "*" left out.
    ["(1+2)(3+4)", 21], ["2pi", 2 * Math.PI], ["2π", 2 * Math.PI], ["3sqrt(4)", 6], ["2(3)", 6], ["2pi^2", 2 * Math.PI ** 2], ["6/2(1+2)", 9], ["-2(3)", -6], ["2√16", 8],
    // Factorials, powers, picking.
    ["0!", 1], ["-3!", -6], ["2^3!", 64], ["5!/3!", 20], ["(0.1*30)!", 6], ["3²+4²", 25], ["2 cubed", 8], ["-3 squared", -9], ["2 to the power of 10", 1024],
    ["52 choose 5", 2598960], ["5 permute 2", 20], ["ncr(5,2)", 10], ["npr(5,2)", 20], ["2*5 choose 2", 20], ["5 choose 0", 1], ["1000000000 choose 2", 499999999500000000],
    // Remainders. % still means per cent, or a remainder between two numbers.
    ["7 mod 2", 1], ["-7 mod 3", 2], ["-7 % 3", -1], ["7.5 mod 2", 1.5], ["2 + 7 mod 4", 5],
    // Lists. Commas separate in them, and stay thousands elsewhere.
    ["max(3,5)", 5], ["max(1,200)", 200], ["min(4, 2, 8)", 2], ["avg(1,2,6)", 3], ["gcd(12, 18)", 6], ["lcm(4,6)", 12], ["pow(2,8)", 256],
    ["log(8, 2)", 3], ["log(1000,10)", 3], ["log(1,000)", 3], ["sqrt(1,024)", 32], ["round(3.14159, 2)", 3.14], ["round(1.005, 2)", 1.01], ["round(0.0000001, 2)", 0],
    // Without brackets, and in words.
    ["sqrt 16", 4], ["√16 + 9", 13], ["square root of 16", 4], ["cube root of 27", 3], ["sin 30°", 0.5], ["ln e", 1], ["12 plus 5", 17], ["10 divided by 4", 2.5], ["6 times 7", 42], ["15 percent of 80", 12],
    // Angles.
    ["cos(60°)", 0.5], ["tan(45 degrees)", 1], ["sin(180 deg)", 0], ["sin((30+60) deg)", 1], ["sin(90 deg - 60 deg)", 0.5], ["cos(2*30 deg)", 0.5], ["sin(1 rad)", Math.sin(1)],
    ["asin(1) in degrees", 90], ["pi/2 to deg", 90], ["180 deg to rad", Math.PI], ["arctan(1) in degrees", 45], ["sinh(0) + cosh(0)", 1],
    ["acos(sqrt(2)*sqrt(2)/2)", 0],
    // A power is read before "choose", however it is written.
    ["2^3 choose 2", 28], ["2 cubed choose 2", 28], ["2^3 permute 2", 56], ["2^-3", 0.125], ["-2^2", -4], ["2^3^2", 512], ["2^--3", 8],
    // Halves below zero, with and without the places said.
    ["round(-1.5)", -2], ["round(-1.5,0)", -2], ["round(-2.5)", -3], ["round(-2.5,0)", -3], ["round(2.5)", 3], ["round(-1.25,1)", -1.3], ["round(-0.4)", 0],
    // sin, cos and tan end a hair off a whole number.
    ["floor(tan(45 deg))", 1], ["floor(2*sin(30 deg))", 1], ["ceil(2*cos(60 deg))", 1], ["round(5*sin(30 deg))", 3], ["round(5*sin(30 deg), 0)", 3],
    ["floor(tan(45 deg) - 0.000001)", 0], ["ceil(2*cos(60 deg) + 0.000001)", 2], ["floor(sin(1))", 0], ["ceil(sin(1))", 1],
  ])("%s", (q, v) => {
    expect(calc(q), q).not.toBeNull();
    expect(calc(q)! / (v || 1)).toBeCloseTo(v ? 1 : 0, 9);
  });

  it.each([
    ["1/0", "divide by zero"], ["5 % 0", "divide by zero"], ["5 mod 0", "divide by zero"], ["0^-1", "divide by zero"], ["1/(1/0)", "divide by zero"], ["1/sin(pi)", "divide by zero"],
    ["sqrt(-1)", "square root"], ["2 + sqrt(-4)*3", "square root"], ["log(0)", "above 0"], ["ln(-1)", "above 0"], ["log(8, 1)", "base"], ["asin(2)", "-1 to 1"],
    ["tan(90 deg)", "tan"], ["tan(pi/2)", "tan"], ["(-8)^(1/3)", "fractional"], ["2.5!", "whole numbers"], ["(-1)!", "whole numbers"], ["5 choose 2.5", "whole numbers"], ["2 choose 5", "more than"],
    ["gcd(1.5, 2)", "whole numbers"], ["171!", "too big"], ["10^400", "too big"], ["exp(1000)", "too big"],
  ])("says why %s has no answer", (q, why) => {
    expect(evaluate(q), q).toEqual({ problem: expect.stringContaining(why) });
    expect(calc(q)).toBeNull();
  });

  it("says when an angle was in radians", () => {
    expect(evaluate("sin(30)")).toMatchObject({ radians: true });
    expect(evaluate("asin(1)")).toMatchObject({ radians: true });
    expect(evaluate("asin(1) in degrees")).toEqual({ value: 90, degrees: true });
    for (const q of ["sin(30 deg)", "sin(pi/2)", "sin(1 rad)", "2+2"]) expect(evaluate(q), q).not.toHaveProperty("radians");
  });

  it.each([
    // Half typed.
    "1/", "sqrt(", "sqrt(-1", "5 choose", "max(3,", "2(3+", "sin(30 d", "1/0 +", "3 plus",
    // Could be read two ways: no answer beats a wrong one.
    "5!!", "sin(30 + 15 deg)", "sin 2pi", "sqrt 2^2", "180/2 deg", "sin(30) in degrees", "45 + 45 in degrees",
    // Not sums.
    "42", "pi", "5e", "2 e", "72 deg", "20° + 5°", "90 degrees", "plus 500", "300 (2006)", "1917 (2019)", "(800) 555-1234", "1 (800) 555-1234", "1(800)555-1234",
    "hello!", "round 2", "floor 3", "max 3", "iphone 15 pro max", "minecraft mod", "life of pi", "3 idiots", "5 times", "3 times a day", "canal plus",
    "choose", "mod", "squared", "sum 41", "log4j", "sin city", "e2e tests", "1/0 error", "c++", "5 km to mi", "72f", "100 usd to inr", "$20", "time in tokyo", "5pm london to ist", "tea 5m", "25m",
  ])("leaves %s alone", (q) => expect(evaluate(q)).toBeNull());
});
