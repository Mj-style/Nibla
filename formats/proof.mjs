// Redoes the math in a hint's proof with Compute Engine.
// Every checker's hints must pass this. It is a test tool, not the checker.
import { ComputeEngine } from '@cortex-js/compute-engine';

const engine = new ComputeEngine();
const relation = /^(?:=|<|>|\\leq?|\\geq?|\\neq?)$/;
const holds = {
  '=': (a, b) => close(a, b),
  '<': (a, b) => a < b && !close(a, b),
  '>': (a, b) => a > b && !close(a, b),
  '\\le': (a, b) => a < b || close(a, b),
  '\\ge': (a, b) => a > b || close(a, b),
  '\\ne': (a, b) => !close(a, b),
};
const close = (a, b) => Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));

/** Splits LaTeX wherever `isSplit` matches outside braces and brackets. */
function split(latex, isSplit) {
  const pieces = [''];
  const splitters = [];
  let depth = 0;
  for (const [token] of latex.matchAll(/\\(?:begin|end)\{[^}]*\}|\\[a-zA-Z]+|\\.|./g)) {
    if (/^(?:[{([]|\\begin\{.*)$/.test(token)) depth += 1;
    if (/^(?:[})\]]|\\end\{.*)$/.test(token)) depth -= 1;
    if (depth === 0 && isSplit(token)) {
      splitters.push(token);
      pieces.push('');
    } else pieces[pieces.length - 1] += token;
  }
  return { pieces: pieces.map((p) => p.trim()), splitters };
}

/** The relations in a line, and whether all of them must be true or just one. */
function readLine(latex) {
  const system = latex.match(/^\\begin\{cases\}(.*)\\end\{cases\}$/);
  const parts = system
    ? split(system[1], (t) => t === '\\\\').pieces.filter(Boolean)
    : split(latex, (t) => t === '\\lor').pieces;
  return {
    every: Boolean(system),
    relations: parts.map((part) => {
      const { pieces, splitters } = split(part, (t) => relation.test(t));
      return { sides: pieces, signs: splitters.map((s) => s.replace(/^(\\[lgn]e)q$/, '$1')) };
    }),
  };
}

function number(latex, values = {}) {
  const parsed = engine.parse(latex);
  if (!parsed.isValid) throw new Error(`the engine can't read ${latex}`);
  for (const name of parsed.unknowns) if (!(name in values)) throw new Error(`no value for ${name}`);
  const result = parsed.subs(values).N();
  if (!Number.isFinite(result.re) || result.im !== 0) throw new Error(`${latex} is not a real number here`);
  return result.re;
}

const isTrue = ({ sides, signs }) => signs.every((sign, i) => holds[sign](sides[i], sides[i + 1]));

export function proofProblems({ step, proof }) {
  const found = [];
  const values = {};
  try {
    for (const [name, value] of Object.entries(proof.values)) values[engine.parse(name).symbol] = engine.number(number(value));

    // Works a line out and compares it with the numbers written in the proof.
    const work = (quote, written, before) => {
      const line = readLine(quote.latex);
      const worked = line.relations.map(({ sides, signs }) => ({
        signs,
        sides: sides.map((side, i) => {
          if (side || i > 0) return number(side, values);
          if (before === undefined) throw new Error(`${quote.latex} starts with a relation but nothing comes before it`);
          return before;
        }),
      }));
      const matches =
        worked.length === written.length &&
        worked.every(({ sides }, i) => sides.length === written[i].length && sides.every((side, j) => close(side, number(written[i][j]))));
      if (!matches) found.push(`${quote.latex} does not come to what the proof says`);
      return { ...line, worked, true: line.every ? worked.every(isTrue) : worked.some(isTrue) };
    };

    const [to, ...beside] = [step.to, ...(step.beside ?? [])];
    // A first line that itself starts with a relation has lost its left side, so only its own values count.
    const from = step.from.map((quote, i) => {
      const leading = readLine(quote.latex).relations[0].sides[0] === '';
      return work(quote, proof.from[i], leading ? number(proof.from[i][0][0]) : undefined);
    });
    from.forEach((line, i) => {
      if (!line.true) found.push(`${step.from[i].latex} is false for these numbers`);
    });
    const last = from[0].worked.at(-1).sides.at(-1);
    beside.forEach((quote, i) => {
      if (work(quote, proof.beside[i], last).true) found.push(`${quote.latex} covers these numbers`);
    });
    const result = work(to, proof.to, last);
    if (result.true) found.push(`${to.latex} is true for these numbers`);
    if (from[0].worked[0].signs.length === 0 && result.relations[0].sides[0] !== '') {
      found.push(`${to.latex} does not continue the expression before it`);
    }
  } catch (error) {
    found.push(error.message);
  }
  return found;
}
