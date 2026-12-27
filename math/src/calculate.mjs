// The calculator: takes lines of LaTeX and what the writer asked for, and gives an exact answer.
import * as p from './polynomial.mjs';
import * as v from './value.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';
import { read, lettersIn } from './read.mjs';
import { evaluate } from './evaluate.mjs';
import { write, writeMatrix } from './write.mjs';
import { decimal } from './decimal.mjs';
import { rowReduce } from './linear.mjs';
import * as m from './matrix.mjs';

/**
 * Answers one request, or says why it can't. It never throws for bad math.
 *
 * @param {{ lines: string[], asked: 'simplify' | 'solve' | 'determinant' | 'inverse' | 'row-reduce', variable?: string }} request
 * @returns {{ latex: string | null, decimal: string | null, assuming: string[] } | { problem: string, line: number, at?: number[] }}
 */
export function calculate({ lines, asked, variable }) {
  p.allow(400000);
  let line = 0;
  try {
    const parsed = lines.map((latex, i) => {
      line = i;
      return read(latex);
    });
    line = 0;
    if (asked === 'simplify') return simplify(parsed);
    if (asked === 'solve') return solve(parsed, variable, (i) => (line = i));
    if (asked in onMatrix) return askMatrix(parsed, onMatrix[asked]);
    throw new Problem('unsupported', `${asked} isn't supported yet`);
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    return { problem: error.code, line, ...(error.at && { at: error.at }) };
  }
}

/** Remembers what an answer takes for granted, such as x not being 0 in 1/x. */
class Assumptions {
  parts = [];
  add = (value) => this.parts.push(value.top);
  latex() {
    const written = this.parts.filter(p.hasLetters).map((part) => write(v.fromPolynomial(p.primitive(part))));
    return [...new Set(written)].map((part) => `${part}\\ne0`);
  }
}

/** The value of a line that is a single expression. */
function expression(parsed, assume) {
  if (parsed.length !== 1 || parsed[0].length !== 1) throw new Problem('unsupported', 'more than one line');
  const [{ sides, signs, at }] = parsed[0];
  // "2+3=" is an expression waiting for its answer.
  const waiting = sides.length === 2 && sides[1] === null && signs[0] === '=';
  if (!waiting && sides.length > 1) throw new Problem('not-an-expression', 'an equation has no single value', at);
  matrixNames(sides[0]);
  return evaluate(sides[0], assume);
}

/**
 * The letters in a tree that usually name matrices. Two of them multiplied are
 * refused, because AB and BA are the same for numbers but not for matrices.
 */
function matrixNames(tree) {
  if (tree === null || typeof tree !== 'object') return new Set();
  if (tree.type === 'letter') return new Set(/^[ABCDMNPQSU]$/.test(tree.name) ? [tree.name] : []);
  const inside = Object.values(tree).map(matrixNames);
  const all = new Set(inside.flatMap((names) => [...names]));
  const multiplies = tree.type === 'power' || (tree.type === 'multiply' && inside.filter((names) => names.size).length > 1);
  if (multiplies && all.size > 1) throw new Problem('ambiguous', `${[...all].join(' and ')} could be numbers or matrices`, tree.at);
  return all;
}

/** An answer as LaTeX and as a decimal. `sign` goes in front of an answer that equals what was written. */
function present(value, sign, assumptions) {
  const entries = m.isMatrix(value) ? value.rows.flat() : [value];
  const decimals = entries.map(decimal);
  const allWhole = entries.every((entry) => v.asRational(entry)?.d === 1n);
  const showDecimal = !allWhole && !decimals.includes(null);
  const relation = decimals.some((close) => close && !close.exact) ? '\\approx' : sign;
  const fill = (texts) => (m.isMatrix(value) ? writeMatrix(value, texts) : texts[0]);
  return {
    latex: sign + fill(entries.map(write)),
    decimal: showDecimal ? relation + fill(decimals.map(({ latex }) => latex)) : null,
    assuming: assumptions.latex(),
  };
}

function simplify(parsed) {
  const assumptions = new Assumptions();
  return present(expression(parsed, assumptions.add), '=', assumptions);
}

const onMatrix = { determinant: m.determinant, inverse: m.inverse, 'row-reduce': m.reduced };

function askMatrix(parsed, work) {
  const assumptions = new Assumptions();
  const value = expression(parsed, assumptions.add);
  if (!m.isMatrix(value)) throw new Problem('not-a-matrix', 'this only works on a matrix');
  // No = in front, because a matrix doesn't equal its determinant or its inverse.
  return present(work(value, assumptions.add), '', assumptions);
}

const isUsualUnknown = (name) => /^[u-z](?:_|$)/.test(name);

/** Which letters to solve for: u to z if there are any, as in kx+y=1, and otherwise every letter. */
function pickUnknowns(letters, variable, equations) {
  if (variable && !letters.includes(variable)) throw new Problem('nothing-to-solve', `${variable} isn't there`);
  if (variable && equations === 1) return [variable];
  const usual = letters.filter(isUsualUnknown);
  const picked = usual.length ? usual : letters;
  return variable && !picked.includes(variable) ? [...picked, variable].sort() : picked;
}

function solve(parsed, variable, onLine) {
  const assumptions = new Assumptions();
  const equations = [];
  parsed.forEach((group, i) => {
    onLine(i);
    for (const { sides, signs, at } of group) {
      if (!signs.length || sides.includes(null)) throw new Problem('not-an-equation', 'nothing to solve', at);
      if (signs.some((sign) => sign !== '=')) throw new Problem('unsupported', 'inequalities', at);
      const values = sides.map((side) => evaluate(side, assumptions.add));
      // x = y = 3 is two equations.
      values.slice(1).forEach((value, j) => {
        const difference = m.subtract(values[j], value);
        // A matrix equation is one equation for each entry.
        const entries = m.isMatrix(difference) ? difference.rows.flat() : [difference];
        entries.forEach((entry) => equations.push({ value: entry, line: i, at }));
      });
    }
  });
  const letters = [...lettersIn(parsed)].sort();
  const unknowns = pickUnknowns(letters, variable && nameOf(variable), equations.length);
  if (!unknowns.length) throw new Problem('nothing-to-solve', 'no letters');
  const givesUnknown = (part) => [...p.atoms(part)].some((atom) => unknowns.includes(atom));

  const matrix = equations.map(({ value, line, at }) => {
    onLine(line);
    if (givesUnknown(value.bottom)) throw new Problem('not-linear', 'an unknown is under a division', at);
    return coefficients(value, unknowns, at);
  });
  // x/x + y = 2 looks linear once the x cancels, but x still can't be 0.
  if (assumptions.parts.some(givesUnknown)) throw new Problem('not-linear', 'an unknown is under a division');
  onLine(0);

  const { rows, pivots, assumed } = rowReduce(matrix);
  assumed.forEach(assumptions.add);
  const about = { unknowns, assuming: assumptions.latex() };
  if (pivots.includes(unknowns.length)) return { outcome: 'none', latex: null, decimal: null, free: [], ...about };

  const free = unknowns.filter((_, column) => !pivots.includes(column));
  const answers = pivots.map((column, i) => {
    const value = unknowns.reduce(
      (sum, name, j) => (j === column ? sum : v.subtract(sum, v.multiply(rows[i][j], v.fromAtom(name)))),
      rows[i][unknowns.length],
    );
    return { name: unknowns[column], value };
  });
  const lines = answers.map(({ name, value }) => `${name}=${write(value)}`);
  const decimals = answers.map(({ name, value }) => {
    const close = decimal(value);
    return close && `${name}${close.exact ? '=' : '\\approx'}${close.latex}`;
  });
  const allWhole = answers.every(({ value }) => v.asRational(value)?.d === 1n);
  return {
    outcome: free.length ? 'infinite' : 'one',
    latex: system(lines),
    decimal: allWhole || decimals.includes(null) ? null : system(decimals),
    free,
    ...about,
  };
}

const system = (lines) => (lines.length > 1 ? `\\begin{cases}${lines.join('\\\\')}\\end{cases}` : lines[0] ?? null);

/** x_1 and x_{1} are the same letter. */
function nameOf(variable) {
  const [{ sides }] = read(variable);
  if (sides.length !== 1 || sides[0].type !== 'letter') throw new Problem('unsupported', 'can only solve for a letter');
  return sides[0].name;
}

/** The number in front of each unknown, then what they add up to: 2x+y-3 gives 2, 1, 3. */
function coefficients({ top, bottom }, unknowns, at) {
  const row = [...unknowns, null].map(() => new Map());
  for (const { c, m } of p.terms(top)) {
    const mine = m.filter(([atom]) => unknowns.includes(atom));
    if (mine.length > 1 || (mine.length && q.compare(mine[0][1], q.one) !== 0)) throw new Problem('not-linear', 'not a linear equation', at);
    const column = mine.length ? unknowns.indexOf(mine[0][0]) : unknowns.length;
    const rest = p.term(mine.length ? c : q.negate(c), m.filter((power) => !mine.includes(power)));
    row[column] = p.add(row[column], rest);
  }
  return row.map((part) => v.divide(v.fromPolynomial(part), v.fromPolynomial(bottom), () => {}));
}
