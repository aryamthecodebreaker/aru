// A small, safe calculator for the command bar: numbers, + - * / % ^,
// brackets, and a few functions. No eval (the CSP forbids it anyway).
//
// Grammar:
//   expr   = term (("+" | "-") term)*
//   term   = unary (("*" | "/" | "%") unary)*
//   unary  = "-" unary | "+" unary | power
//   power  = atom ("^" unary)?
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
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E };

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
    } else if (c === "÷") {
      out.push({ t: "op", v: "/" });
      i++;
    } else if (/[a-z]/i.test(c)) {
      const m = /^[a-z]+/i.exec(src.slice(i))!;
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
  const text = src.trim().replace(/^=/, "");
  if (!text || text.length > 200) return null;
  // "15% of 80" -> (15)/100*(80)
  const of = /^(.+?)\s*%\s*of\s+(.+)$/i.exec(text);
  if (of) return calc(`(${of[1]})/100*(${of[2]})`);
  const toks = tokenize(text);
  if (!toks || toks.length < 2) return null;
  if (!toks.some((t) => t.t === "op" || t.t === "name")) return null;
  let p = 0;
  const peek = () => toks[p];
  const isOp = (v: string) => peek()?.t === "op" && peek()!.v === v;

  const expr = (): number => {
    let v = term();
    while (isOp("+") || isOp("-")) {
      const op = toks[p++].v;
      const r = term();
      v = op === "+" ? v + r : v - r;
    }
    return v;
  };
  const term = (): number => {
    let v = unary();
    while (isOp("*") || isOp("/") || isOp("%")) {
      const op = toks[p++].v;
      // "20%" at the end of a term, or before + or -, means per cent.
      if (op === "%" && (p >= toks.length || isOp("+") || isOp("-") || isOp(")"))) {
        v = v / 100;
        continue;
      }
      const r = unary();
      v = op === "*" ? v * r : op === "/" ? v / r : v % r;
    }
    return v;
  };
  const unary = (): number => {
    if (isOp("-")) {
      p++;
      return -unary();
    }
    if (isOp("+")) {
      p++;
      return unary();
    }
    return power();
  };
  const power = (): number => {
    const base = atom();
    if (isOp("^")) {
      p++;
      return Math.pow(base, unary());
    }
    return base;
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
        return f(v);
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
  if (Number.isInteger(v) && Math.abs(v) < 1e15) return v.toLocaleString("en-US");
  const r = Number(v.toPrecision(12));
  if (Math.abs(r) >= 1e15 || (r !== 0 && Math.abs(r) < 1e-6)) return r.toExponential(6);
  return r.toLocaleString("en-US", { maximumFractionDigits: 10 });
}
