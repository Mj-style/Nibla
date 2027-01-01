// The calculator: takes lines of LaTeX and what the writer asked for, and gives an exact answer.
import * as p from './polynomial.mjs';
import * as v from './value.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';
import { attempt } from './attempt.mjs';
import { read, lettersIn } from './read.mjs';
import { evaluate } from './evaluate.mjs';
import { write, writeMatrix } from './write.mjs';
import { decimal } from './decimal.mjs';
import { rowReduce } from './linear.mjs';
import { highestPower, onlyNeeded, solvePolynomial, withoutForbidden, writeSolution } from './roots.mjs';
import * as m from './matrix.mjs';
import { refuseLargeProducts } from './squares.mjs';
import { hasCalculus, needsCalculus, pickVariable, workOutLine } from './calculus/calculus.mjs';

/**
 * Answers one request, or says why it can't. It never throws for bad math.
 *
 * @param {{ lines: string[], asked: 'simplify' | 'solve' | 'determinant' | 'inverse' | 'row-reduce' | 'differentiate' | 'integrate', variable?: string }} request
 * @returns {{ latex: string | null, decimal: string | null, assuming: string[] } | { problem: string, line: number, at?: number[] }}
 */
export function calculate({ lines, asked, variable }) {
  let line = 0;
  const result = attempt(() => {
    const parsed = lines.map((latex, i) => {
      line = i;
      return asked in byVariable ? readFunction(latex, asked === 'integrate') : read(latex, { calculus: true });
    });
    line = 0;
    if (asked === 'simplify') return simplify(parsed);
    if (asked === 'solve') return solve(parsed, variable, (i) => (line = i));
    if (asked in byVariable) return byVariable[asked](parsed, variable ? nameOf(variable) : named.get(parsed[0]));
    if (asked in onMatrix) return askMatrix(parsed, onMatrix[asked]);
    throw new Problem('unsupported', `${asked} isn't supported yet`);
  });
  if (result.latex?.length > longest) return { problem: 'too-big', line: 0 };
  return result.problem ? { ...result, line } : result;
}

// No page has room for an answer longer than this.
const longest = 20000;

/** Remembers what an answer takes for granted, such as x not being 0 in 1/x. */
class Assumptions {
  parts = [];
  conditions = [];
  add = (value) => this.parts.push(value.top);
  /** Remembers any other kind of condition, already written as LaTeX. */
  require = (condition) => this.conditions.push(condition);
  latex() {
    const written = this.parts.filter(p.hasLetters).map((part) => write(v.fromPolynomial(p.primitive(part))));
    return [...new Set([...written.map((part) => `${part}\\ne0`), ...this.conditions])];
  }
}

/** The tree of a line that is a single expression. */
function expressionTree(parsed) {
  if (parsed.length !== 1 || parsed[0].length !== 1) throw new Problem('unsupported', 'more than one line');
  const [{ sides, signs, at }] = parsed[0];
  // "2+3=" is an expression waiting for its answer.
  const waiting = sides.length === 2 && sides[1] === null && signs[0] === '=';
  if (!sides[0]) throw new Problem('unreadable', 'nothing before the =', at);
  if (!waiting && sides.length > 1) throw new Problem('not-an-expression', 'an equation has no single value', at);
  // RC and Q_0 e^{-t/C} are numbers in a derivative or integral, and matrices are refused there anyway.
  if (!hasCalculus(sides[0])) checkMatrixNames(sides[0]);
  return sides[0];
}
/** The value of a line that is a single expression. */
const expression = (parsed, assume) => evaluate(expressionTree(parsed), assume);

/**
 * Refuses products where a capital letter could name a matrix, because AB and BA
 * are the same for numbers but not for matrices. When solving, that includes Ax=b.
 * Gives back which such names a tree has, and whether it has letters or a written matrix.
 */
function checkMatrixNames(tree, solving = false, known = new Map()) {
  const none = { names: new Set(), letters: false, matrix: false };
  if (tree === null || typeof tree !== 'object') return none;
  if (tree.type === 'letter') return { ...none, letters: true, names: new Set(/^[ABCDMNPQSUXY](?:_|$)/.test(tree.name) && !known.has(tree.name) ? [tree.name] : []) };
  const inside = Object.fromEntries(Object.entries(tree).map(([key, part]) => [key, checkMatrixNames(part, solving, known)]));
  const parts = Object.values(inside);
  const names = new Set(parts.flatMap((part) => [...part.names]));
  const matrix = parts.some((part) => part.matrix);
  const clash = (one, other) =>
    one.names.size > 0 && (other.matrix || (other.names.size > 0 && names.size > 1) || (solving && other.letters && [...one.names].some((name) => /^[ABCD]$/.test(name))));
  const isClash = tree.type === 'multiply' && (clash(inside.left, inside.right) || clash(inside.right, inside.left));
  if (isClash || (tree.type === 'power' && names.size > 1)) throw new Problem('ambiguous', 'numbers or matrices', tree.at);
  const isNumber = tree.type === 'determinant' || tree.type === 'absolute';
  return { names, letters: parts.some((part) => part.letters), matrix: (matrix || tree.type === 'matrix') && !isNumber };
}

/** The decimal, or null if there is none or it can't be worked out. The exact answer still stands. */
function decimalOrNull(value) {
  try {
    return decimal(value);
  } catch (error) {
    if (error instanceof Problem) return null;
    throw error;
  }
}

/** An answer as LaTeX and as a decimal. `sign` goes in front of an answer that equals what was written. */
function present(value, sign, assumptions) {
  const entries = m.isMatrix(value) ? value.rows.flat() : [value];
  const decimals = entries.map(decimalOrNull);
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
  const tree = expressionTree(parsed);
  if (needsCalculus(tree)) return presentLine(tree, '=');
  const assumptions = new Assumptions();
  return present(evaluate(tree, assumptions.add), '=', assumptions);
}

/** Answers a line with functions, derivatives or integrals. */
function presentLine(tree, sign) {
  refuseLargeProducts(tree);
  const { value, latex, approximate, decimal: close, assuming } = workOutLine(tree);
  if (value) return { ...present(value, sign, new Assumptions()), assuming };
  if (approximate) return { latex: `\\approx${approximate}`, decimal: null, assuming };
  return { latex: sign + latex, decimal: close && `\\approx${close}`, assuming };
}

// No = in front of these either, because x^2 doesn't equal its derivative.
const byVariable = {
  differentiate(parsed, variable) {
    const inside = expressionTree(parsed);
    return presentLine({ type: 'derivative', at: inside.at, inside, variable: variable ?? pickVariable(inside), order: 1 }, '');
  },
  integrate(parsed, variable) {
    const inside = expressionTree(parsed);
    // The writer already typed the dx.
    if (inside.type === 'integral' && (!variable || variable === inside.variable)) return presentLine(inside, '');
    return presentLine({ type: 'integral', at: inside.at, inside, variable: variable ?? pickVariable(inside), from: null, to: null }, '');
  },
};

// The letter in f(t)=..., for lines that have one.
const named = new WeakMap();

/** Reads what to differentiate or integrate. It may have y= or f(t)= in front, and a dx at the end to integrate. */
function readFunction(latex, forIntegral) {
  const [name, letter] = latex.match(/^\s*(?:y|[a-zA-Z]\s*(?:\\left)?\(\s*([a-zA-Z])\s*(?:\\right)?\))\s*=(?=.*\S)/) ?? [''];
  // Blanks keep places in the LaTeX right.
  const rest = ' '.repeat(name.length) + latex.slice(name.length);
  let parsed;
  if (forIntegral && !rest.includes('\\int') && /(?:d|\\differentialD|\\mathrm\s*\{?d\}?)\s*(?:[a-zA-Z]|\\[a-zA-Z]+)/.test(rest)) {
    const sign = '\\int ';
    try {
      parsed = read(sign + rest, { calculus: true });
    } catch (error) {
      if (error instanceof Problem && error.at) error.at = error.at.map((place) => Math.max(0, place - sign.length));
      throw error;
    }
  } else parsed = read(rest, { calculus: true, forIntegral });
  if (letter) named.set(parsed, letter);
  return parsed;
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

/** Letters that a line gives a number, such as k=2, or b=k+1 once k is known. */
function knownLetters(parsed, onLine) {
  const known = new Map();
  const given = new Set(); // the letters that a line gives a number outright
  for (let before = -1; before < known.size; ) {
    before = known.size;
    parsed.forEach((group, i) => {
      onLine(i);
      for (const { sides, signs } of group) {
        if (signs.join() !== '=' || sides.includes(null)) continue;
        for (const [name, side] of [sides, [...sides].reverse()]) {
          const isNew = name.type === 'letter' && !known.has(name.name);
          if (!isNew || [...lettersIn(side)].some((letter) => !known.has(letter))) continue;
          const value = evaluate(side, undefined, known);
          if (m.isMatrix(value)) continue;
          known.set(name.name, value);
          if (!lettersIn(side).size) given.add(name.name);
        }
      }
    });
  }
  return { known, given };
}

/** Which letters to solve for: u to z if any isn't given a number, as in kx+y=1, and otherwise every letter. */
function pickUnknowns(letters, variable, equations, given) {
  if (variable && !letters.includes(variable)) throw new Problem('nothing-to-solve', `${variable} isn't there`);
  if (variable && equations === 1) return [variable];
  const usual = letters.filter(isUsualUnknown);
  const picked = usual.some((name) => !given.has(name)) ? usual : letters;
  return variable && !picked.includes(variable) ? [...picked, variable].sort() : picked;
}

function solve(parsed, variable, onLine) {
  const assumptions = new Assumptions();
  const { known, given } = knownLetters(parsed, onLine);
  const equations = [];
  parsed.forEach((group, i) => {
    onLine(i);
    for (const { sides, signs, at } of group) {
      if (!signs.length || sides.includes(null)) throw new Problem('not-an-equation', 'nothing to solve', at);
      if (signs.some((sign) => sign !== '=')) throw new Problem('unsupported', 'inequalities', at);
      sides.forEach((side) => checkMatrixNames(side, true, known));
      const values = sides.map((side) => evaluate(side, assumptions.add, known));
      // x = y = 3 is two equations.
      values.slice(1).forEach((value, j) => {
        const difference = m.subtract(values[j], value);
        // A matrix equation is one equation for each entry.
        const entries = m.isMatrix(difference) ? difference.rows.flat() : [difference];
        entries.filter((entry) => !v.isZero(entry)).forEach((entry) => equations.push({ value: entry, line: i, at }));
      });
    }
  });
  const letters = [...lettersIn(parsed)].sort();
  const wanted = pickUnknowns(letters, variable && nameOf(variable), equations.length, given);
  if (!wanted.length) throw new Problem('nothing-to-solve', 'no letters');
  const unknowns = wanted.filter((name) => !known.has(name));
  const givesUnknown = (part) => [...p.atoms(part)].some((atom) => unknowns.includes(atom));

  // With one unknown under a division, multiply out, solve, and drop what makes a bottom zero.
  // No equation is left when it all cancels, as in x/x=1.
  const isDivided = assumptions.parts.some(givesUnknown) || equations.some(({ value }) => givesUnknown(value.bottom));
  if (unknowns.length === 1 && equations.length <= 1 && isDivided) {
    let equation = { value: v.fromNumber(0), line: 0 };
    if (equations.length) {
      equation = equations[0];
    }
    onLine(equation.line);
    if (parsed.some((group) => invertsRoots(group, known))) {
      throw new Problem('not-linear', 'an unknown is under a division, next to an inverse matrix with roots', equation.at);
    }
    return solveDivided(equation.value, unknowns[0], wanted, assumptions, givesUnknown);
  }

  if (equations.length === 1 && unknowns.length === 1 && !isDivided) {
    const { top } = equations[0].value;
    if (highestPower(top, unknowns[0]) > 1) {
      onLine(equations[0].line);
      const solutions = solvePolynomial(top, unknowns[0], assumptions.add, assumptions.require);
      return presentSolutions(solutions, unknowns[0], assumptions);
    }
  }

  const matrix = equations.map(({ value, line, at }) => {
    onLine(line);
    if (givesUnknown(value.bottom)) throw new Problem('not-linear', 'an unknown is under a division', at);
    return coefficients(value, unknowns, at);
  });
  onLine(0);
  // x/x + y = 2 looks linear once the x cancels, but x still can't be 0.
  if (assumptions.parts.some(givesUnknown)) throw new Problem('not-linear', 'an unknown is under a division');

  const { rows, pivots, assumed } = rowReduce(matrix, unknowns.length);
  assumed.forEach(assumptions.add);
  const about = { unknowns: wanted, assuming: assumptions.latex() };
  // Rows without a pivot say 0 = something, so that something must be 0.
  const leftover = rows.slice(pivots.length).map((row) => row.at(-1)).filter((value) => !v.isZero(value));
  if (leftover.some((value) => !v.hasLetters(value))) return { outcome: 'none', latex: null, decimal: null, free: [], ...about };
  if (leftover.length) throw new Problem('depends', 'only has a solution for some values of the other letters');

  const free = unknowns.filter((_, column) => !pivots.includes(column));
  const solved = new Map(known);
  pivots.forEach((column, i) => {
    const value = unknowns.reduce(
      (sum, name, j) => (j === column ? sum : v.subtract(sum, v.multiply(rows[i][j], v.fromAtom(name)))),
      rows[i][unknowns.length],
    );
    solved.set(unknowns[column], value);
  });
  const answers = wanted.filter((name) => solved.has(name)).map((name) => ({ name, value: solved.get(name) }));
  const lines = answers.map(({ name, value }) => `${name}=${write(value)}`);
  const decimals = answers.map(({ name, value }) => {
    const close = decimalOrNull(value);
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

/**
 * Whether a tree has the inverse of a matrix with both letters and roots in it. An inverse divides
 * by one pivot after another, and reports only their product, because the separate pivots cancel.
 * Next to a root they may not, and then nobody can say which values of a letter are forbidden.
 */
function invertsRoots(tree, known) {
  if (tree === null || typeof tree !== 'object') {
    return false;
  }
  if (tree.type === 'power') {
    const base = evaluate(tree.base, undefined, known);
    if (m.isMatrix(base) && v.asRational(evaluate(tree.exponent, undefined, known)).n < 0n) {
      const entries = base.rows.flat();
      const powers = entries.flatMap(({ top, bottom }) => [...p.terms(top), ...p.terms(bottom)]).flatMap((term) => term.m);
      if (entries.some(v.hasLetters) && powers.some(([, power]) => power.d !== 1n)) {
        return true;
      }
    }
  }
  return Object.values(tree).some((part) => invertsRoots(part, known));
}

/**
 * Solves value = 0 where the unknown is under a division, such as 2/x-4 = 0. The top of the
 * value must be 0, and nothing that was divided by may be.
 */
function solveDivided(value, unknown, wanted, assumptions, givesUnknown) {
  const forbidden = assumptions.parts.filter(givesUnknown);
  const divided = [];
  for (const part of assumptions.parts) {
    if (!givesUnknown(part) && p.hasLetters(part)) {
      divided.push(v.fromPolynomial(part));
    }
  }
  const none = { outcome: 'none', latex: null, decimal: null, free: [], unknowns: wanted };
  // It is 0 wherever it has a value at all, so only what was divided by is left out.
  if (v.isZero(value)) {
    keepNeeded(assumptions, divided, { solutions: null, divided, top: [], bottoms: [], apart: [] });
    forbidden.forEach((part) => assumptions.parts.push(part));
    return { ...none, outcome: 'infinite', free: [unknown], assuming: assumptions.latex() };
  }
  // The bottom is made of those, because invertsRoots refused the one case where it isn't. So it
  // only has to stand in for them if there are none. No equation is known where that happens.
  if (!forbidden.length) {
    forbidden.push(value.bottom);
  }
  // From here on, the solutions themselves are kept clear of what is forbidden.
  const conditions = [...divided];
  const add = (condition) => conditions.push(v.fromPolynomial(condition.top));
  const left = withoutForbidden(value.top, forbidden, unknown, add);
  let solutions = [];
  if (left.degree > 0) {
    solutions = solvePolynomial(left.polynomial, unknown, add, assumptions.require, left.isForbidden);
  } else if (p.hasLetters(left.polynomial)) {
    // The unknown is gone. What is left says 0 = something.
    throw new Problem('depends', 'only has a solution for some values of the other letters');
  }
  keepNeeded(assumptions, conditions, { solutions, divided, top: left.top, bottoms: left.bottoms, apart: left.apart });
  if (left.degree > 0) {
    return presentSolutions(solutions, unknown, assumptions);
  }
  return { ...none, assuming: assumptions.latex() };
}

/** Replaces the conditions that something isn't 0 by the ones that the answer needs. */
function keepNeeded(assumptions, conditions, about) {
  assumptions.parts = [];
  for (const condition of onlyNeeded(conditions, about)) {
    assumptions.parts.push(condition.top);
  }
}

/** Writes the solutions of an equation such as x^2-4=0 as x=-2\lor x=2. */
function presentSolutions(solutions, unknown, assumptions) {
  const about = { free: [], unknowns: [unknown], assuming: assumptions.latex() };
  // The equation may still have complex solutions, so the app shouldn't say that it has none at all.
  if (!solutions.length) {
    return { outcome: 'none', reason: 'not-real', latex: null, decimal: null, ...about };
  }

  const lines = [];
  const decimals = [];
  let showDecimals = false;
  let allHaveDecimals = true;
  for (const solution of solutions) {
    let sign = '=';
    if (solution.near) {
      sign = '\\approx';
    }
    lines.push(`${unknown}${sign}${writeSolution(solution)}`);
    const close = solution.decimal;
    if (!close) {
      allHaveDecimals = false;
    } else if (close.exact) {
      decimals.push(`${unknown}=${close.latex}`);
    } else {
      decimals.push(`${unknown}\\approx${close.latex}`);
    }
    // Whole numbers and rounded solutions are decimals already.
    const isWhole = solution.value && v.asRational(solution.value)?.d === 1n;
    if (!solution.near && !isWhole) {
      showDecimals = true;
    }
  }
  let outcome = 'one';
  if (solutions.length > 1) {
    outcome = 'several';
  }
  let decimal = null;
  if (showDecimals && allHaveDecimals) {
    decimal = decimals.join('\\lor ');
  }
  return { outcome, latex: lines.join('\\lor '), decimal, ...about };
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
