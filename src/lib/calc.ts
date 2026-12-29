// A small, safe calculator for the command bar: numbers, + - * / % ^,
// brackets, and a few functions. No eval (the CSP forbids it anyway).
//
// Grammar:
//   expr    = term (("+" | "-") term)*
//   term    = unary (("*" | "/" | "%" | "mod" | "% of") unary | pick)*
//             a pick with nothing before it is a hidden "*": 2(3+4), 2pi
//   unary   = "-" unary | "+" unary | pick
//   pick    = power (("choose" | "permute") power)?
//   power   = postfix postfix-percent? ("^" ("-" | "+")* power)?
//   postfix = atom ("!" | "squared" | "cubed" | "deg" | "rad")?
//   atom    = number | constant | name "(" expr ("," expr)* ")" | name postfix | "(" expr ")"
//
// "deg" only means something inside sin, cos and tan, or before "to rad".

/** What a function can't take, said to the person who typed it. */
const SAY = {
  zero: "Can't divide by zero",
  root: "A negative number has no real square root",
  log: "Logs only work on numbers above 0",
  base: "A log's base must be above 0, and not 1",
  arc: "asin and acos only take numbers from -1 to 1",
  acosh: "acosh only takes numbers from 1 up",
  atanh: "atanh only takes numbers between -1 and 1",
  tan: "tan has no value at that angle",
  power: "A negative number to a fractional power has no real answer",
  factorial: "Factorials only work on whole numbers, 0 and up",
  pick: "This only works on whole numbers, 0 and up",
  few: "Can't pick more than there are",
  whole: "gcd and lcm only work on whole numbers",
  big: "That's too big to work out",
} as const;

type Func = {
  f: (x: number) => number;
  /** Which numbers it takes, and what to say about the others. */
  takes?: (x: number) => boolean;
  say?: string;
};
const plain = (f: (x: number) => number): Func => ({ f });
/** 1.0000000000000002 is 1 that got rounded on the way: acos(sqrt(2)*sqrt(2)/2). */
const toOne = (x: number) => (Math.abs(x) > 1 && Math.abs(x) - 1 <= 4 * Number.EPSILON ? Math.sign(x) : x);
const above0 = (f: (x: number) => number): Func => ({ f, takes: (x) => x > 0, say: SAY.log });
const arc = (f: (x: number) => number): Func => ({ f: (x) => f(toOne(x)), takes: (x) => Math.abs(toOne(x)) <= 1, say: SAY.arc });

/** Halves go away from zero, below it too: -1.5 is -2, as 1.5 is 2. */
const round = (x: number) => Math.sign(x) * Math.round(Math.abs(x));

const ASIN = arc(Math.asin);
const ACOS = arc(Math.acos);
const FUNCS: Record<string, Func> = {
  sqrt: { f: Math.sqrt, takes: (x) => x >= 0, say: SAY.root },
  abs: plain(Math.abs),
  round: plain(round),
  floor: plain(Math.floor),
  ceil: plain(Math.ceil),
  ln: above0(Math.log),
  log: above0(Math.log10),
  log10: above0(Math.log10),
  log2: above0(Math.log2),
  sin: plain(Math.sin),
  cos: plain(Math.cos),
  tan: plain(Math.tan),
  asin: ASIN,
  acos: ACOS,
  atan: plain(Math.atan),
  arcsin: ASIN,
  arccos: ACOS,
  arctan: plain(Math.atan),
  sinh: plain(Math.sinh),
  cosh: plain(Math.cosh),
  tanh: plain(Math.tanh),
  asinh: plain(Math.asinh),
  acosh: { f: Math.acosh, takes: (x) => x >= 1, say: SAY.acosh },
  atanh: { f: Math.atanh, takes: (x) => Math.abs(x) < 1, say: SAY.atanh },
  exp: plain(Math.exp),
  cbrt: plain(Math.cbrt),
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E, tau: 2 * Math.PI };

const TRIG = new Set(["sin", "cos", "tan"]);
/** Jump from one whole number to the next. */
const STEPS = new Set(["round", "floor", "ceil"]);
const ARC = new Set(["asin", "acos", "atan", "arcsin", "arccos", "arctan"]);
/** Read without brackets too: "sqrt 16". Not "round 2" or "floor 3", which are things to look up. */
const BARE = new Set(["sqrt", "cbrt", "ln", "log", "sin", "cos", "tan"]);
/** Take a list. In these a comma always starts the next number: max(1,200) is 200. */
const LISTS = new Set(["min", "max", "avg", "average", "mean", "gcd", "lcm", "pow", "ncr", "npr"]);
/** Take a second number if there is one: log(8, 2), round(pi, 2). */
const SECOND = new Set(["log", "round"]);

/** Said between two numbers: "7 mod 2", "100 choose 2". */
const BETWEEN: Record<string, string> = {
  plus: "+", minus: "-", times: "*", mod: "mod", modulo: "mod",
  choose: "choose", ncr: "choose", permute: "permute", npr: "permute",
};
/** Said after a number. */
const AFTER: Record<string, string> = {
  squared: "squared", cubed: "cubed",
  deg: "deg", degs: "deg", degree: "deg", degrees: "deg",
  rad: "rad", rads: "rad", radian: "rad", radians: "rad",
};
/** One character that stands for another way of writing it. */
const SIGNS: Record<string, string> = {
  // "3 x 4" and "3×4" mean multiply; a bare x elsewhere is not a name we know.
  "×": "*", x: "*", X: "*", "·": "*", "⋅": "*",
  // Typographic minus (U+2212, as Aru formats negatives) and en dash (from Word).
  "−": "-", "–": "-",
  "÷": "/", "²": "squared", "³": "cubed", "°": "deg",
};

/** A number and how far off it may be. Only sin, cos and tan bring an error
 *  in: sin(pi) is 1.2e-16, because pi itself is rounded. It is carried along
 *  from there, so sums without them keep their exact values and a small real
 *  answer such as sin(30)/10000000 stays.
 *  `deg`: written in degrees. `v` is in radians either way. */
type Val = { v: number; err: number; deg?: boolean };
/** 0 when nothing is left of `v` but its error. */
const dropNoise = ({ v, err, deg }: Val): Val => (Math.abs(v) <= err ? { v: 0, err, deg } : { v, err, deg });
/** Past this, the angle's own rounding says nothing about the answer. */
const MOST_NOISE = 1e-9;
const EPS = Number.EPSILON;

const own = <T>(o: Record<string, T>, k: string): T | undefined => (Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined);

const trigNoise = (x: Val) => Math.min(4 * EPS * Math.abs(x.v), MOST_NOISE) + x.err;

function applied(name: string, f: (x: number) => number, x: Val): Val {
  const v = f(x.v);
  if (TRIG.has(name)) return dropNoise({ v, err: trigNoise(x) });
  if (!x.err) return { v, err: 0 };
  const off = Math.max(Math.abs(f(x.v + x.err) - v), Math.abs(f(x.v - x.err) - v));
  return { v, err: Number.isFinite(off) ? off : 0 };
}

/** The whole number `x` stands for (0.1*30 is a hair over 3), or null. */
function whole(x: Val): number | null {
  const n = Math.round(x.v);
  return Math.abs(x.v - n) <= x.err + 4 * EPS * Math.abs(x.v) ? n : null;
}

/** n * (n-1) * ... for k numbers. Stops once it is past any number. */
function falling(n: number, k: number): number {
  let r = 1;
  for (let i = 0; i < k && Number.isFinite(r); i++) r *= n - i;
  return r;
}
function choose(n: number, k: number): number {
  const few = Math.min(k, n - k);
  let r = 1;
  // Whole at every step, and at least doubling, so this ends soon.
  for (let i = 1; i <= few && Number.isFinite(r); i++) r = (r * (n - few + i)) / i;
  return Math.round(r);
}
const gcd = (a: number, b: number): number => {
  while (b) [a, b] = [b, a % b];
  return a;
};

type Tok = (
  | { t: "num"; v: number; /** Written as 2e3. */ sci: boolean }
  | { t: "op"; v: string; /** Written as a word: "plus". */ word?: boolean }
  | { t: "name"; v: string }
) & { /** A space comes before it. */ gap: boolean };

const POSTFIX = new Set(["!", ...Object.values(AFTER)]);

function tokenize(src: string): Tok[] | null {
  const out: Tok[] = [];
  // For each open bracket, whether commas in it always separate.
  const lists: boolean[] = [];
  let i = 0;
  let gap = false;
  while (i < src.length) {
    const c = src[i];
    if (/\s/.test(c)) {
      i++;
      gap = true;
      continue;
    }
    const last = out[out.length - 1];
    if (/[0-9.]/.test(c)) {
      // Thousands separators are allowed inside a number: 12,500.75
      const m = (lists[lists.length - 1] ? /^(\d*)(\.\d+)?/ : /^(\d{1,3}(,\d{3})+|\d*)(\.\d+)?/).exec(src.slice(i));
      if (!m || !m[0] || m[0] === ".") return null;
      // 2e3, but not 2e, which is 2 times e.
      const exp = /^e[-+]?\d+/i.exec(src.slice(i + m[0].length))?.[0] ?? "";
      out.push({ t: "num", v: Number(m[0].replace(/,/g, "") + exp), sci: !!exp, gap });
      i += m[0].length + exp.length;
    } else if ("+-*/%^(),!".includes(c)) {
      if (c === "(") lists.push(last?.t === "name" && LISTS.has(last.v));
      if (c === ")") lists.pop();
      out.push({ t: "op", v: c, gap });
      i++;
    } else if (own(SIGNS, c)) {
      out.push({ t: "op", v: SIGNS[c], gap });
      i++;
    } else if (c === "√" || c === "π") {
      out.push({ t: "name", v: c === "√" ? "sqrt" : "pi", gap });
      i++;
    } else if (/[a-z]/i.test(c)) {
      const m = /^[a-z][a-z0-9]*/i.exec(src.slice(i))!;
      const name = m[0].toLowerCase();
      const op = own(AFTER, name) ?? (last ? own(BETWEEN, name) : undefined);
      out.push(op ? { t: "op", v: op, word: true, gap } : { t: "name", v: name, gap });
      i += m[0].length;
    } else {
      return null;
    }
    gap = false;
  }
  return out;
}

/** An answer, or why there is none. */
export type Answer = {
  value: number;
  /** Asked for in degrees: "asin(1) in degrees". */
  degrees?: boolean;
  /** An angle was read or given in radians, without anyone saying so. */
  radians?: boolean;
};
export type Asked = Answer | { problem: string };

const TO_ANGLE = /\s+(?:in|to|as)\s+(deg(?:ree)?s?|rad(?:ian)?s?)$/i;

/** What `src` comes to, a `problem` when it is a calculation that has no
 *  answer (1/0), or null when it isn't one. Something half typed, such as
 *  "2+", isn't one yet. A bare number ("42") is not a calculation: the
 *  command bar would show it for every number typed. */
export function evaluate(src: string): Asked | null {
  let text = src.trim();
  // Looked at before anything else: a long paste isn't a sum, and the searches
  // below are slow in one.
  if (text.length > 300) return null;
  text = text
    .replace(/^=/, "")
    .replace(/\s*[=?]$/, "")
    .replace(/^(?:what(?:'s| is)|calc(?:ulate)?)\s+/i, "")
    .replace(/\*\*/g, "^");
  if (!text || text.length > 200) return null;
  const angle = TO_ANGLE.exec(text)?.[1][0].toLowerCase();
  text = text
    .replace(TO_ANGLE, "")
    .replace(/\b(?:the )?(square|cube) root\b/gi, (_, which: string) => (which.toLowerCase() === "cube" ? "cbrt" : "sqrt"))
    .replace(/\b(sqrt|cbrt) of\b/gi, "$1")
    .replace(/\b(?:raised )?to the power(?: of)?\b/gi, "^")
    .replace(/\bdivided by\b/gi, "/")
    .replace(/\bmultiplied by\b/gi, "*")
    .replace(/\s*\bper ?cent\b(?!\s*[\d(])/gi, "%");
  const toks = tokenize(text);
  if (!toks?.length) return null;
  const [first, second] = toks;
  if (toks.length < 2 && !(first.t === "num" && first.sci)) return null;
  // "plus 500" is a name, not a sum. So is "5e", on its own.
  if (first.t === "op" && first.word) return null;
  if (toks.length === 2 && first.t === "num" && second.t === "name" && second.v === "e") return null;
  if (angle) {
    // Only an angle turns into another: "30 deg to rad", "asin(1) in degrees".
    // "sin(30) in degrees" more likely means the 30.
    const has = (names: string[]) => toks.some((t) => t.t !== "num" && names.includes(t.v));
    if (has([...TRIG]) || !has([...ARC, ...(angle === "d" ? ["pi", "tau", "rad"] : ["deg"])])) return null;
  }

  let p = 0;
  let problem: string | null = null;
  let degreesOk = !!angle;
  let radians = false;
  const peek = () => toks[p];
  const isOp = (v: string) => peek()?.t === "op" && peek()!.v === v;
  const give = (up: string): never => {
    throw new Error(up);
  };
  /** No answer, but keep reading: it is only worth saying if the rest makes sense. */
  const no = (why: string): Val => {
    problem ??= why;
    return { v: NaN, err: 0 };
  };

  /** "15% of 80" is 15/100*80: it binds like a multiplication, so
   *  "50% of 80 + 20" is 60, not 50% of 100. */
  const isPercentOf = () => {
    const next = toks[p + 1];
    return isOp("%") && next?.t === "name" && next.v === "of";
  };

  // Only a standalone postfix percentage is relative in addition/subtraction.
  type Operand = Val & { percent?: boolean };
  const times = (a: Val, b: Val): Val => {
    if (a.deg && b.deg) give("degrees");
    return { v: a.v * b.v, err: Math.abs(a.v) * b.err + Math.abs(b.v) * a.err, deg: a.deg || b.deg };
  };
  const over = (a: Val, b: Val): Val => {
    // "180/2 deg" could be either; better no answer than the wrong one.
    if (b.deg) give("degrees");
    if (b.v === 0) return no(SAY.zero);
    return { v: a.v / b.v, err: a.err / Math.abs(b.v) + (Math.abs(a.v) * b.err) / (b.v * b.v), deg: a.deg };
  };
  const expr = (): Val => {
    let left: Val = term();
    while (isOp("+") || isOp("-")) {
      const op = (toks[p++] as { v: string }).v;
      const r = term();
      const d = r.percent ? times(left, r) : r;
      // "30 + 15 deg": 30 of what?
      if (!left.deg !== !d.deg) give("degrees");
      const v = op === "+" ? left.v + d.v : left.v - d.v;
      const err = left.err + d.err;
      // A sum that should cancel leaves noise too: sin(pi/6) - 0.5.
      left = err ? dropNoise({ v, err: err + EPS * Math.max(Math.abs(left.v), Math.abs(d.v)), deg: left.deg }) : { v, err: 0, deg: left.deg };
    }
    return left;
  };

  /** Is a "*" left out here, as in 2(3+4), 2pi and 3sqrt(4)? Never before a
   *  number: "(800) 555-1234" is a phone number. */
  const isHiddenTimes = () => {
    const t = peek();
    if (!t) return false;
    if (t.t === "op" && t.v === "(") {
      // "300 (2006)" is a film.
      const close = toks[p + 2];
      return !(t.gap && toks[p + 1]?.t === "num" && close?.t === "op" && close.v === ")");
    }
    if (t.t !== "name") return false;
    if (t.v === "e") return !t.gap;
    return own(CONSTS, t.v) !== undefined || own(FUNCS, t.v) !== undefined || LISTS.has(t.v);
  };
  const term = (): Operand => {
    let left = unary();
    for (;;) {
      if (isPercentOf()) {
        p += 2;
        left = times(over(left, { v: 100, err: 0 }), unary());
      } else if (isOp("*")) {
        p++;
        left = times(left, unary());
      } else if (isOp("/")) {
        p++;
        left = over(left, unary());
      } else if (isOp("%") || isOp("mod")) {
        const op = (toks[p++] as { v: string }).v;
        const r = unary();
        if (left.deg || r.deg) give("degrees");
        if (r.v === 0) left = no(SAY.zero);
        else {
          const rest = left.v % r.v;
          // "mod" is the mathematicians' one: -7 mod 3 is 2.
          left = { v: op === "mod" && rest && rest < 0 !== r.v < 0 ? rest + r.v : rest, err: left.err };
        }
      } else if (isHiddenTimes()) {
        left = times(left, pick());
      } else {
        return left;
      }
    }
  };
  const unary = (): Operand => {
    if (isOp("-") || isOp("+")) {
      const op = (toks[p++] as { v: string }).v;
      const r = unary();
      return op === "-" ? { ...r, v: -r.v } : r;
    }
    return pick();
  };
  /** How many ways to take k things out of n, in any order or in each order. */
  const ways = (n: Val, k: Val, ordered: boolean): Val => {
    const [a, b] = [whole(n), whole(k)];
    if (a === null || b === null || a < 0 || b < 0) return no(SAY.pick);
    if (b > a) return no(SAY.few);
    return { v: ordered ? falling(a, b) : choose(a, b), err: 0 };
  };
  const pick = (): Operand => {
    const n = power();
    if (!isOp("choose") && !isOp("permute")) return n;
    const ordered = isOp("permute");
    p++;
    return ways(n, power(), ordered);
  };
  const raised = (base: Val, to: number): Val => {
    if (base.deg) give("degrees");
    if (base.v === 0 && to < 0) return no(SAY.zero);
    if (base.v < 0 && Number.isFinite(to) && !Number.isInteger(to)) return no(SAY.power);
    return applied("^", (x) => Math.pow(x, to), base);
  };
  const power = (): Operand => {
    let base = postfix();
    const next = toks[p + 1];
    // Keep binary modulo when % is followed by the start of an operand.
    const percent = isOp("%") && (!next || (next.t === "op" && next.v !== "("));
    if (percent) {
      p++;
      base = over(base, { v: 100, err: 0 });
    }
    if (isOp("^")) {
      p++;
      const to = exponent();
      if (to.deg) give("degrees");
      return raised(base, to.v);
    }
    return { ...base, percent };
  };
  /** Leaves a "choose" after it alone: 2^3 choose 2 is 8 choose 2. */
  const exponent = (): Operand => {
    if (!isOp("-") && !isOp("+")) return power();
    const minus = isOp("-");
    p++;
    const r = exponent();
    return minus ? { ...r, v: -r.v } : r;
  };
  const factorial = (x: Val): Val => {
    const n = whole(x);
    if (n === null || n < 0) return no(SAY.factorial);
    return { v: falling(n, n), err: 0 };
  };
  const postfix = (): Val => {
    const x = atom();
    const t = peek();
    if (t?.t !== "op" || !POSTFIX.has(t.v)) return x;
    p++;
    // One at most: 5!! means something else again.
    const after = peek();
    if (after?.t === "op" && POSTFIX.has(after.v)) give("twice");
    if (t.v === "!") return x.deg ? give("degrees") : factorial(x);
    if (t.v === "squared" || t.v === "cubed") return raised(x, t.v === "squared" ? 2 : 3);
    if (!degreesOk || x.deg) give("degrees");
    return t.v === "deg" ? { v: (x.v * Math.PI) / 180, err: x.err, deg: true } : x;
  };
  const inBrackets = (): Val => {
    const v = expr();
    if (!isOp(")")) give("bracket");
    p++;
    return v;
  };
  const called = (name: string, x: Val): Val => {
    const fn = own(FUNCS, name)!;
    if (Number.isNaN(x.v)) return x;
    if (fn.takes && !fn.takes(x.v)) return no(fn.say!);
    if (name === "tan" && Math.abs(Math.cos(x.v)) <= trigNoise(x)) return no(SAY.tan);
    // tan(45 deg) is a hair under 1: floor must not make that 0, nor round
    // take 2.5 for less. Only sums with sin, cos or tan carry such an error.
    const half = STEPS.has(name) && x.err ? whole({ v: 2 * x.v, err: 2 * x.err }) : null;
    if (half !== null) return { v: fn.f(half / 2), err: 0 };
    return applied(name, fn.f, { v: x.v, err: x.err });
  };
  /** Were the angles from token `from` to here given as plain numbers? */
  const plainAngle = (from: number) =>
    !toks.slice(from, p).some((t) => (t.t === "op" && (t.v === "deg" || t.v === "rad")) || (t.t === "name" && (t.v === "pi" || t.v === "tau")));
  /** Runs `read` as what a function is given, where degrees mean something only to sin, cos and tan. */
  const within = <T>(name: string, read: () => T): T => {
    const [before, from] = [degreesOk, p];
    degreesOk = TRIG.has(name);
    const got = read();
    degreesOk = before;
    if (ARC.has(name) || (TRIG.has(name) && plainAngle(from))) radians = true;
    return got;
  };
  const listed = (name: string, xs: Val[]): Val => {
    const [a, b] = xs;
    if (xs.some((x) => Number.isNaN(x.v))) return { v: NaN, err: 0 };
    if (["pow", "ncr", "npr", ...SECOND].includes(name) && xs.length !== 2) give("count");
    switch (name) {
      case "pow":
        return raised(a, b.v);
      case "ncr":
      case "npr":
        return ways(a, b, name === "npr");
      case "log":
        if (!(a.v > 0)) return no(SAY.log);
        if (!(b.v > 0) || b.v === 1) return no(SAY.base);
        // Exact for the usual bases: log(1000, 10) is 3, not 2.9999999999999996.
        return applied("log", (x) => (b.v === 10 ? Math.log10(x) : b.v === 2 ? Math.log2(x) : Math.log(x) / Math.log(b.v)), a);
      case "round": {
        const places = whole(b);
        if (places === null || places < 0 || places > 15) return give("places");
        if (places === 0) return called("round", a);
        // Through the written number, so 1.005 rounds the way it reads.
        const v = Number(`${Math.round(Number(`${Math.abs(a.v)}e${places}`))}e-${places}`);
        // Very big and very small numbers are written with an e already.
        return { v: Number.isNaN(v) ? Number(a.v.toFixed(places)) : Math.sign(a.v) * v, err: 0 };
      }
      case "gcd":
      case "lcm": {
        const all = xs.map(whole);
        if (all.some((n) => n === null || !Number.isSafeInteger(n))) return no(SAY.whole);
        const v = (all as number[]).map(Math.abs).reduce((m, n) => (name === "gcd" ? gcd(m, n) : m && n ? (m / gcd(m, n)) * n : 0));
        return { v, err: 0 };
      }
      case "min":
      case "max":
        return xs.reduce((m, x) => ((name === "min" ? x.v < m.v : x.v > m.v) ? x : m));
      default:
        return { v: xs.reduce((s, x) => s + x.v, 0) / xs.length, err: Math.max(...xs.map((x) => x.err)) };
    }
  };
  const atom = (): Val => {
    const t = toks[p++];
    if (!t) return give("end");
    if (t.t === "num") return { v: t.v, err: 0 };
    if (t.t === "op") return t.v === "(" ? inBrackets() : give("unexpected");
    const c = own(CONSTS, t.v);
    if (c !== undefined) return { v: c, err: 0 };
    const list = LISTS.has(t.v);
    if (!list && !own(FUNCS, t.v)) return give("unknown");
    if (isOp("(")) {
      p++;
      return within(t.v, () => {
        const xs = [expr()];
        while (isOp(",")) {
          p++;
          xs.push(expr());
        }
        if (!isOp(")")) give("bracket");
        p++;
        if (list || (xs.length > 1 && SECOND.has(t.v))) return listed(t.v, xs);
        return xs.length > 1 ? give("count") : called(t.v, xs[0]);
      });
    }
    if (!BARE.has(t.v)) return give("brackets");
    const x = within(t.v, postfix);
    // "sin 2pi" and "sqrt 2^2" can be read two ways.
    if (isHiddenTimes() || isOp("^") || isOp("%")) give("brackets");
    return called(t.v, x);
  };

  try {
    const { v } = expr();
    if (p !== toks.length) return null;
    if (problem) return { problem };
    const value = angle === "d" ? (v * 180) / Math.PI : v;
    if (!Number.isFinite(value)) return { problem: SAY.big };
    return { value, ...(angle === "d" ? { degrees: true } : {}), ...(radians && !angle ? { radians } : {}) };
  } catch {
    return null;
  }
}

/** The value of `src`, or null when it has none or isn't a calculation. */
export function calc(src: string): number | null {
  const got = evaluate(src);
  return got && "value" in got ? got.value : null;
}

/** A result for display: up to 12 significant digits, no float noise. */
export function formatCalc(v: number): string {
  if (!Number.isFinite(v)) return "--";
  // Negative zero formats as "-0"; it is just zero here.
  const n = v === 0 ? 0 : v;
  if (Number.isInteger(n) && Math.abs(n) < 1e15) return n.toLocaleString("en-US");
  const r = Number(n.toPrecision(12));
  if (Math.abs(r) >= 1e15 || (r !== 0 && Math.abs(r) < 1e-6)) return r.toExponential(6);
  return r.toLocaleString("en-US", { maximumFractionDigits: 10 });
}
