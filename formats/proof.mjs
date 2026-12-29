// Redoes the math in a hint's proof with Compute Engine, and rejects steps the
// README says must be `unsure`. Every checker's hints must pass this.
// It is a test tool, not the checker: it can't find slips, only confirm them.
import { ComputeEngine } from '@cortex-js/compute-engine';
import { definedName, isBare, isContinued, isStatement, readLine, tokens } from './latex.mjs';

// 100 digits, so rounding can't be mistaken for a real difference.
const engine = new ComputeEngine();
engine.precision = 100;
engine.tolerance = 1e-60;

const notYet = /\\partial|\\over(?![a-zA-Z])|\\int|\\iint|\\oint|\\lim|'|\\nabla|\\approx|\\times/;
const functions = new Set(['f', 'g', 'h', 'y', 'F', 'G', 'H']);

/**
 * Every Greek letter the math reader knows (`greek` in math/src/read.mjs), and a few more. A test compares the
 * two. \pi isn't here, because d\pi is a circle's edge.
 */
export const greek =
  /^\\(?:var[a-zA-Z]+|alpha|beta|gamma|delta|epsilon|zeta|eta|theta|iota|kappa|lambda|mu|nu|xi|omicron|rho|sigma|tau|upsilon|phi|chi|psi|omega|Gamma|Delta|Theta|Lambda|Xi|Pi|Sigma|Upsilon|Phi|Psi|Omega|ell|hbar)$/;

const space = /^(?:\s|~|\\[,:;!> ]|\\(?:left|right|q?quad|(?:thin|med|thick)space|(?:display|text)style|[bB]igg?[lr]?))$/;
const fonts = 'mathrm|mathit|mathbf|mathsf|mathnormal|text|textrm|textit|operatorname|boldsymbol|bm|rm|it';

/** The symbols of a line, without spaces, fonts and \left and \right. \mathrm{d}, {d} and \differentialD are a d. */
function symbolsOf(latex) {
  const plainD = latex.replace(new RegExp(`\\\\(?:${fonts})\\s*\\{\\s*d\\s*\\}|\\\\differentialD(?![a-zA-Z])`, 'g'), ' d ');
  const plainText = plainD.replace(new RegExp(`\\\\(?:${fonts})(?![a-zA-Z])`, 'g'), ' ');
  return tokens(plainText).filter((token) => !space.test(token));
}

/** The same symbols without braces, except those around a power or a subscript. */
function withoutBraces(symbols) {
  const found = [];
  const kept = [];
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === '{') {
      kept.push(/^[_^]$/.test(symbols[i - 1] ?? ''));
      if (kept.at(-1)) {
        found.push('{');
      }
    } else if (symbols[i] === '}') {
      if (kept.pop()) {
        found.push('}');
      }
    } else {
      found.push(symbols[i]);
    }
  }
  return found;
}

/** Where the power after a d ends, so that d^{2}y is read like dy. Without a power, that is right after the d. */
function afterPower(symbols, at) {
  if (symbols[at] !== '^') {
    return at;
  }
  if (symbols[at + 1] === '{') {
    return symbols.indexOf('}', at) + 1;
  }
  return at + 2;
}

/**
 * Whether a small change, such as dx, d\lambda, d^{2}y or d(x^{2}), is somewhere in these symbols, which have no
 * braces. Any d counts, unless it ends there or a sign, a number, a subscript or another power comes after it.
 */
function hasChange(symbols) {
  const notChanged = /^(?:[-+*\/=<>,_^\d.)\]]|\\(?:cdot|div|pm|leq?|geq?|neq?|lor|\\|\}))$/;
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === 'd') {
      const next = symbols[afterPower(symbols, i + 1)];
      if (next !== undefined && !notChanged.test(next)) {
        return true;
      }
    }
  }
  return false;
}

/** The symbols of one part of a fraction, from `start`: everything in a pair of braces, or one symbol. */
function partFrom(symbols, start) {
  let depth = 0;
  for (let i = start; i < symbols.length; i++) {
    if (symbols[i] === '{') {
      depth += 1;
    } else if (symbols[i] === '}') {
      depth -= 1;
    }
    if (depth === 0) {
      return symbols.slice(start, i + 1);
    }
  }
  return symbols.slice(start);
}

/** The symbols on one side of a slash. `direction` is -1 for what is before it and 1 for what is after. It ends at the next + or = or bracket. */
function besideSlash(symbols, slash, direction) {
  const found = [];
  let depth = 0;
  for (let i = slash + direction; i >= 0 && i < symbols.length; i += direction) {
    const symbol = symbols[i];
    if (depth === 0 && /^(?:[-+=<>]|\\(?:pm|leq?|geq?|neq?|lor|\\))$/.test(symbol)) {
      break;
    }
    if (/^[([{]$/.test(symbol)) {
      depth += direction;
    } else if (/^[)\]}]$/.test(symbol)) {
      depth -= direction;
    }
    if (depth < 0) {
      break;
    }
    found.push(symbol);
  }
  if (direction === -1) {
    found.reverse();
  }
  return found;
}

/**
 * Whether a line has a derivative, or a small change such as the dx in y\,dy=2x\,dx.
 *
 * A d is often just a letter, for a distance or a difference: \frac{d}{4} is a quarter of it. The checker
 * reads dx as a small change everywhere, but d(x+1) and d^{2}x are products. Those are a derivative only
 * in a fraction with a d first or a small change above, and a small change below, as in \frac{d}{d(x^{2})}.
 * If in doubt the answer is yes: a good hint that is refused does no harm, but a false one that passes does.
 */
function hasDerivative(latex) {
  const symbols = symbolsOf(latex);
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === 'd') {
      let next = i + 1;
      // d{x} and d{}x are dx too.
      while (symbols[next] === '{' || (symbols[next] === '}' && symbols[next - 1] === '{')) {
        next += 1;
      }
      if (/^[a-zA-Z]$/.test(symbols[next] ?? '') || greek.test(symbols[next] ?? '')) {
        return true;
      }
    }
    let above = null;
    let below = null;
    if (/^\\[a-z]*frac$/.test(symbols[i])) {
      above = partFrom(symbols, i + 1);
      below = partFrom(symbols, i + 1 + above.length);
    } else if (/^(?:\/|\\div)$/.test(symbols[i])) {
      above = besideSlash(symbols, i, -1);
      below = besideSlash(symbols, i, 1);
    }
    if (above && hasChange(withoutBraces(below))) {
      const top = withoutBraces(above);
      const startsWithD = /^[-+([]*d/.test(top.join(''));
      if (startsWithD || hasChange(top)) {
        return true;
      }
    }
  }
  return false;
}

function parse(latex) {
  const parsed = engine.parse(latex);
  if (!parsed.isValid) throw new Error(`the engine can't read ${latex}`);
  return parsed;
}

/** Makes a(b+c) a product and [x+1] a bracket instead of a list, and gives each f(x) in the proof a plain name. */
function plain(latex, calls) {
  let text = latex.replace(/\\(?:left|right)\s*(?=\\?[()[\]{}])/g, '').replace(/\\[,:;! ]/g, ' ').replace(/\\\{/g, '[').replace(/\\\}/g, ']');
  calls.forEach((call, i) => (text = text.replaceAll(call, `Q_{${i}}`)));
  // Only a round bracket can hold what a function is given, so y[x+1] is a product.
  text = text.replace(/(\\sqrt\s*\[[^\]]*\])|(\\[a-zA-Z]+|[a-zA-Z0-9})\]])?\s*\[|\]/g, (all, root, before) => root ?? (all === ']' ? ')' : before ? `${before}\\cdot(` : '('));
  // The same for x_{2}(x+1) and \beta(3-1).
  text = text.replace(/(_(?:\w|\{\w+\})|\\(?:alpha|beta|gamma|delta|theta|lambda|mu|omega|rho|sigma|tau|phi|psi|pi))\s*\(/g, '$1\\cdot(');
  return text.replace(/(^|[^\\a-zA-Z]|(?<!\\[a-zA-Z]*)[a-zA-Z])([a-zA-Z])\s*\(/g, (all, before, letter) =>
    functions.has(letter) ? all : `${before}${letter}\\cdot(`,
  );
}

function difference(a, b) {
  const { re, im } = parse(`(${a})-(${b})`).N();
  if (!Number.isFinite(re) || im !== 0) throw new Error(`${a} or ${b} is not a real number`);
  if (Math.abs(re) < 1e-50) return 0;
  if (Math.abs(re) < 1e-30) throw new Error(`${a} and ${b} are too close to tell apart`);
  return re;
}

/** Every part of a parsed line that is worked out: the line itself, and what is inside it. */
function partsOf(expression) {
  const found = [expression];
  for (const inside of expression.ops ?? []) {
    found.push(...partsOf(inside));
  }
  return found;
}

/**
 * The engine cancels while it reads: \frac{a-4}{a-4} is 1, with no a in it. So a line is also read as it
 * is written. This gives the letters that are really there, except the f of f(x), which isn't a number.
 */
const asWritten = (latex) => engine.parse(latex, { form: 'raw' });
const lettersAsWritten = (latex) =>
  asWritten(latex).unknowns.filter((letter) => !(functions.has(letter) && new RegExp(`(?<![a-zA-Z\\\\])${letter}\\s*\\(`).test(latex)));

/** Refuses numbers that make something below a fraction line zero, even if the engine would cancel it. */
function checkFractions(latex, values) {
  for (const part of partsOf(asWritten(latex))) {
    if (part.operator === 'Divide') {
      const below = part.ops[1].canonical.subs(values).latex;
      if (difference(below, '0') === 0) {
        throw new Error(`${latex} is not a real number, because it divides by zero`);
      }
    }
  }
}

const holds = {
  '=': (d) => d === 0,
  '<': (d) => d < 0,
  '>': (d) => d > 0,
  '\\le': (d) => d <= 0,
  '\\ge': (d) => d >= 0,
  '\\ne': (d) => d !== 0,
};
const isTrue = ({ sides, signs }) => signs.every((sign, i) => holds[sign](difference(sides[i], sides[i + 1])));

function unsureReasons({ from, to }, unknowns, symbolOf) {
  const found = [];
  const [before] = from;
  const known = new Set(from.flatMap((quote) => [...unknowns(quote.latex)]));
  const used = unknowns(to.latex);
  if (isBare(to.latex)) found.push('the new line is a bare expression');
  if (isBare(before.latex) && isStatement(to.latex)) found.push('a full equation does not continue a bare expression');
  if (isContinued(before.latex) && isStatement(to.latex)) found.push('a full equation does not continue an expression');
  if (isContinued(to.latex) && isStatement(before.latex) && !definedName(before.latex)) {
    found.push('the new line continues an equation that is not a definition');
  }
  if ([...used].some((v) => !known.has(v))) found.push('the new line has a new variable');
  const single = from.length === 1 && !readLine(before.latex).every;
  // In y=2(x+3), then =2x+5, the y is still there, on the left.
  const defined = isContinued(to.latex) && definedName(before.latex);
  const lost = [...known].filter((v) => !used.has(v) && !(defined && v === symbolOf(defined)));
  if (single && lost.length) found.push(`the new line loses ${lost.join(' and ')}`);
  if (single && used.size === 2) {
    const [a, b] = used;
    const swapped = to.latex.replace(/\\[a-zA-Z]+|./g, (t) => (t === a ? b : t === b ? a : t));
    if (swapped === before.latex) found.push(`the new line swaps ${a} and ${b}`);
  }
  return found;
}

export function proofProblems({ step, proof }) {
  const beside = step.beside ?? [];
  const earlier = step.earlier ?? [];
  const everyLine = [...step.from, ...earlier, ...beside, step.to];
  const skipped = [...everyLine.map((quote) => quote.latex), ...(step.assuming ?? [])].filter((latex) => notYet.test(latex) || hasDerivative(latex));
  if (skipped.length) return skipped.map((latex) => `${latex} is a kind of math that must be unsure for now`);

  const found = [];
  try {
    const calls = Object.keys(proof.values).filter((key) => key.includes('('));
    const values = {};
    for (const [key, value] of Object.entries(proof.values)) {
      if (/\.|\\cdot\s*10\^/.test(value)) found.push(`${value} should be exact, such as a fraction`);
      values[parse(plain(key, calls)).symbol] = parse(value);
    }
    const read = (side) => parse(plain(side, calls));
    const lettersIn = (side) => [...read(side).unknowns, ...lettersAsWritten(plain(side, calls))];
    const unknowns = (latex) => new Set(readLine(latex).relations.flatMap((r) => r.sides.filter(Boolean).flatMap((s) => lettersIn(s))));
    const work = (side) => {
      const parsed = read(side);
      for (const v of lettersIn(side)) if (!(v in values)) throw new Error(`no value for ${v}`);
      checkFractions(plain(side, calls), values);
      const { latex } = parsed.subs(values);
      difference(latex, '0');
      return latex;
    };

    // Works a line out and compares it with the numbers written in the proof.
    const redo = (quote, written, borrowed) => {
      const { every, relations } = readLine(quote.latex);
      const worked = relations.map(({ sides, signs }) => ({ signs, sides: sides.map((side) => (side ? work(side) : borrowed)) }));
      const matches =
        worked.length === written.length &&
        worked.every(({ sides }, i) => sides.length === written[i].length && sides.every((side, j) => difference(side, written[i][j]) === 0));
      if (!matches) found.push(`${quote.latex} does not come to what the proof says`);
      return { last: worked.at(-1).sides.at(-1), true: every ? worked.every(isTrue) : worked.some(isTrue) };
    };

    found.push(...unsureReasons(step, unknowns, (name) => read(name).symbol));
    // If the first line itself starts with a relation, its left side is taken from the proof.
    const from = step.from.map((quote, i) => redo(quote, proof.from[i], proof.from[i][0][0]));
    from.forEach((line, i) => {
      if (!line.true) found.push(`${step.from[i].latex} is false for these numbers`);
    });
    earlier.forEach((quote, i) => {
      if (!redo(quote, proof.earlier[i]).true) found.push(`${quote.latex} is false for these numbers`);
    });
    for (const condition of step.assuming ?? []) {
      const { every, relations } = readLine(condition);
      const worked = relations.map(({ sides, signs }) => ({ signs, sides: sides.map(work) }));
      if (!(every ? worked.every(isTrue) : worked.some(isTrue))) found.push(`the condition ${condition} is false for these numbers`);
    }
    beside.forEach((quote, i) => {
      if (redo(quote, proof.beside[i], from[0].last).true) found.push(`${quote.latex} covers these numbers`);
    });
    if (redo(step.to, proof.to, from[0].last).true) found.push(`${step.to.latex} is true for these numbers`);
  } catch (error) {
    found.push(error.message);
  }
  return found;
}
