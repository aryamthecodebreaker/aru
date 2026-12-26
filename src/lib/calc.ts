// A small, safe calculator for the command bar: numbers, + - * / % ^,
// brackets, and a few functions. No eval (the CSP forbids it anyway).
//
// Grammar:
//   expr   = term (("+" | "-") term)*
//   term   = unary (("*" | "/" | "%") unary)*
//   unary  = "-" unary | "+" unary | power
//   power  = atom postfix-percent? ("^" unary)?
//   atom   = number | name | name "(" expr ")" | "(" expr ")"

const FUNCS: Record<string, (x: number) => number> = {
  sqrt: Math.sqrt,
  abs: Math.abs,
  round: Math.round,
  floor: Math.floor,
  ceil: Math.ceil,
  ln: Math.log,
  log: Math.log10,
  sin: Math.sin,
  cos: Math.cos,
  tan: Math.tan,
  asin: Math.asin,
  acos: Math.acos,
  atan: Math.atan,
  exp: Math.exp,
  log2: Math.log2,
  cbrt: Math.cbrt,
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E };

const TRIG = new Set(["sin", "cos", "tan"]);

/** 0 when `v` is only the rounding error of a number as big as `size`:
 *  sin(pi) is 1.2e-16, because pi itself is rounded. Judged where the error
 *  arises, so a small real answer such as sin(30)/10000000 stays. */
const dropNoise = (v: number, size: number) =>
  Math.abs(v) <= 4 * Number.EPSILON * size ? 0 : v;

type Tok = { t: "num"; v: number } | { t: "op"; v: string } | { t: "name"; v: string };

function tokenize(src: string): Tok[] | null {
  const out: Tok[] = [];
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === " ") {
      i++;
    } else if (/[0-9.]/.test(c)) {
      // Thousands separators are allowed inside a number: 12,500.75
      const m = /^(\d{1,3}(,\d{3})+|\d*)(\.\d+)?/.exec(src.slice(i));
      if (!m || !m[0] || m[0] === ".") return null;
      out.push({ t: "num", v: Number(m[0].replace(/,/g, "")) });
      i += m[0].length;
    } else if ("+-*/%^()".includes(c)) {
      out.push({ t: "op", v: c });
      i++;
    } else if (c === "×" || c === "x" || c === "X") {
      // "3 x 4" and "3×4" mean multiply; a bare x elsewhere is not a name we know.
      out.push({ t: "op", v: "*" });
      i++;
    } else if (c === "−" || c === "–") {
      // Typographic minus (U+2212, as Aru formats negatives) and en dash (from Word).
      out.push({ t: "op", v: "-" });
      i++;
    } else if (c === "÷") {
      out.push({ t: "op", v: "/" });
      i++;
    } else if (/[a-z]/i.test(c)) {
      const m = /^[a-z][a-z0-9]*/i.exec(src.slice(i))!;
      out.push({ t: "name", v: m[0].toLowerCase() });
      i += m[0].length;
    } else {
      return null;
    }
  }
  return out;
}

/** The value of `src`, or null when it isn't a calculation. A bare number
 *  ("42") is not a calculation: the command bar would show it for every
 *  number typed. */
export function calc(src: string): number | null {
  const text = src
    .trim()
    .replace(/^=/, "")
    .replace(/\s*[=?]$/, "")
    .replace(/^(?:what(?:'s| is)|calc(?:ulate)?)\s+/i, "")
    .replace(/\*\*/g, "^");
  if (!text || text.length > 200) return null;
  // "15% of 80" -> 15/100*80, binding only the number (or bracket) before
  // it, so "50% of 80 + 20" is 60, not 50% of 100.
  if (/%\s*of\s/i.test(text)) {
    const rewritten = text.replace(/(\([^()]*\)|\d+(?:\.\d+)?)\s*%\s*of\s+/gi, "$1/100*");
    return rewritten === text ? null : calc(rewritten);
  }
  const toks = tokenize(text);
  if (!toks || toks.length < 2) return null;
  if (!toks.some((t) => t.t === "op" || t.t === "name")) return null;
  // With sin, cos or tan about, a sum that should cancel leaves noise too:
  // sin(pi/6) - 0.5. Plain sums keep their exact values.
  const hasTrig = toks.some((t) => t.t === "name" && TRIG.has(t.v));
  let p = 0;
  const peek = () => toks[p];
  const isOp = (v: string) => peek()?.t === "op" && peek()!.v === v;

  // Only a standalone postfix percentage is relative in addition/subtraction.
  type Operand = { value: number; percent?: boolean };
  const expr = (): number => {
    let v = term().value;
    while (isOp("+") || isOp("-")) {
      const op = toks[p++].v;
      const r = term();
      const d = r.percent ? v * r.value : r.value;
      const sum = op === "+" ? v + d : v - d;
      v = hasTrig ? dropNoise(sum, Math.max(Math.abs(v), Math.abs(d))) : sum;
    }
    return v;
  };
  const term = (): Operand => {
    let left = unary();
    while (isOp("*") || isOp("/") || isOp("%")) {
      const op = toks[p++].v;
      const r = unary().value;
      const v = left.value;
      left = { value: op === "*" ? v * r : op === "/" ? v / r : v % r };
    }
    return left;
  };
  const unary = (): Operand => {
    if (isOp("-") || isOp("+")) {
      const op = toks[p++].v;
      const r = unary();
      return op === "-" ? { ...r, value: -r.value } : r;
    }
    return power();
  };
  const power = (): Operand => {
    let base = atom();
    const next = toks[p + 1];
    // Keep binary modulo when % is followed by the start of an operand.
    const percent = isOp("%") &&
      (!next || (next.t === "op" && ["+", "-", "*", "/", "^", ")"].includes(next.v)));
    if (percent) {
      p++;
      base /= 100;
    }
    if (isOp("^")) {
      p++;
      return { value: Math.pow(base, unary().value) };
    }
    return { value: base, percent };
  };
  const atom = (): number => {
    const t = toks[p++];
    if (!t) throw new Error("end");
    if (t.t === "num") return t.v;
    if (t.t === "op" && t.v === "(") {
      const v = expr();
      if (!isOp(")")) throw new Error("bracket");
      p++;
      return v;
    }
    if (t.t === "name") {
      if (t.v in CONSTS) return CONSTS[t.v];
      const f = FUNCS[t.v];
      if (f && isOp("(")) {
        p++;
        const v = expr();
        if (!isOp(")")) throw new Error("bracket");
        p++;
        return TRIG.has(t.v) ? dropNoise(f(v), Math.abs(v)) : f(v);
      }
    }
    throw new Error("unexpected");
  };

  try {
    const v = expr();
    if (p !== toks.length || !Number.isFinite(v)) return null;
    return v;
  } catch {
    return null;
  }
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
