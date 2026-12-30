// Redoes the math in a hint's proof with Compute Engine, and rejects steps the
// README says must be `unsure`. Every checker's hints must pass this.
// It is a test tool, not the checker: it can't find slips, only confirm them.
import { ComputeEngine } from '@cortex-js/compute-engine';
import { hasDerivative } from './derivative.mjs';
import { definedName, isBare, isContinued, isStatement, readLine } from './latex.mjs';

// 100 digits, so rounding can't be mistaken for a real difference.
const engine = new ComputeEngine();
engine.precision = 100;
engine.tolerance = 1e-60;

const notYet = /\\partial|\\over(?![a-zA-Z])|\\int|\\iint|\\oint|\\lim|'|\\nabla|\\approx|\\times/;
const functions = new Set(['f', 'g', 'h', 'y', 'F', 'G', 'H']);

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

/** What a line without letters comes to. Throws if that isn't a real number. */
function realNumber(latex) {
  const { re, im } = parse(latex).N();
  if (!Number.isFinite(re) || im !== 0) {
    throw new Error(`${latex} is not a real number`);
  }
  return re;
}

function difference(a, b) {
  const re = realNumber(`(${a})-(${b})`);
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

/**
 * Refuses numbers for which a fraction, a root or a power in a line has no real value, even if the engine would
 * cancel that part: a zero below a fraction line, or the root in (\sqrt{x})^{2} at x=-1. It checks nothing else,
 * so a logarithm that cancels still gets through.
 */
function checkEveryPart(latex, values) {
  for (const part of partsOf(asWritten(latex))) {
    if (part.operator === 'Divide') {
      const below = part.ops[1].canonical.subs(values).latex;
      if (difference(below, '0') === 0) {
        throw new Error(`${latex} is not a real number, because it divides by zero`);
      }
    } else if (/^(?:Sqrt|Root|Power)$/.test(part.operator)) {
      // A tiny power such as 10^{-31} is fine. An odd root of a negative number is real too.
      realNumber(part.canonical.subs(values).latex);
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
      checkEveryPart(plain(side, calls), values);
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
