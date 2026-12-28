// Works lines out with numbers put in for their letters, exactly.
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { decimal, signOf } from '../decimal.mjs';
import { evaluate } from '../evaluate.mjs';
import { isMatrix } from '../matrix.mjs';
import { Problem } from '../problem.mjs';
import { nodes } from './line.mjs';

/**
 * Runs some math, and gives null if it has no answer, such as a division by zero.
 * Running out of time is different: it must stop the whole check, because a check
 * that skipped some numbers could miss the ones that show a step is fine.
 */
export function maybe(work) {
  try {
    return work();
  } catch (error) {
    if (error instanceof Problem && error.code !== 'too-big') return null;
    throw error;
  }
}

/** What a tree comes to, or null if it has no value. `known` maps letters to values, which may hold letters too. */
export function valueOf(tree, known = new Map()) {
  return maybe(() => {
    const value = evaluate(tree, () => {}, known);
    if (isMatrix(value)) return null;
    for (const node of nodes(tree)) {
      if (node.type !== 'power' || node.exponent.type === 'number') continue;
      const exponent = v.asRational(evaluate(node.exponent, () => {}, known));
      if (!exponent || exponent.d === 1n) continue;
      // People disagree about (-8)^{2/3}, so it proves nothing.
      if (signOf(evaluate(node.base, () => {}, known)) < 0) return null;
    }
    return value;
  });
}

const holds = { '=': (s) => s === 0, '<': (s) => s < 0, '>': (s) => s > 0, '<=': (s) => s <= 0, '>=': (s) => s >= 0, '!=': (s) => s !== 0 };
/** Whether "a sign b" is true. Only the sign of a difference that isn't zero is ever worked out in decimals. */
const isTrue = (sign, a, b) => {
  const gap = v.subtract(a, b);
  if (sign === '=' || sign === '!=') return holds[sign](v.isZero(gap) ? 0 : 1);
  return holds[sign](signOf(gap));
};

/** A line at some numbers: { sides, true, last }, or null if any side has no value. */
export function workOut(line, point, borrowed = null) {
  const sides = [];
  const truths = [];
  for (const relation of line.relations) {
    const values = relation.sides.map((side) => (side ? valueOf(side, point) : borrowed));
    if (values.includes(null) || values.some(v.hasLetters)) return null;
    const truth = maybe(() => relation.signs.every((sign, i) => isTrue(sign, values[i], values[i + 1])));
    if (truth === null) return null;
    sides.push(values);
    truths.push(truth);
  }
  return { sides, true: line.isExpression || (line.every ? truths.every(Boolean) : truths.some(Boolean)), last: sides.at(-1).at(-1) };
}

/** The value of `value` once letters in it are replaced. */
export function substitute(value, known) {
  const work = (polynomial) =>
    p.terms(polynomial).reduce((sum, { c, m }) => {
      const factors = m.map(([atom, power]) => (known.has(atom) ? v.power(known.get(atom), power, () => {}) : v.fromPolynomial(p.term(q.one, [[atom, power]]))));
      return v.add(sum, factors.reduce(v.multiply, v.fromRational(c)));
    }, v.fromNumber(0));
  return v.divide(work(value.top), work(value.bottom), () => {});
}

export const lettersOf = (value) => [...new Set([...p.atoms(value.top), ...p.atoms(value.bottom)])].filter(p.isLetter);

/** The coefficients of a polynomial in one letter, as [power, value] pairs, or null if a power isn't whole. */
export function coefficients(polynomial, letter) {
  const found = new Map();
  for (const { c, m } of p.terms(polynomial)) {
    const { n, d } = p.powerOf(m, letter);
    if (d !== 1n || n < 0n) return null;
    const rest = p.term(c, m.filter(([atom]) => atom !== letter));
    found.set(Number(n), p.add(found.get(Number(n)) ?? new Map(), rest));
  }
  return new Map([...found].filter(([, part]) => !p.isZero(part)).map(([n, part]) => [n, v.fromPolynomial(part)]));
}
export const degree = (parts) => Math.max(0, ...parts.keys());

/** A value as an ordinary decimal number. Only for judging sizes, never for deciding what is equal. */
export function toNumber(value) {
  const { latex } = maybe(() => decimal(value)) ?? {};
  return latex === undefined ? NaN : Number(latex.replace(/\\cdot10\^\{(.*)\}/, 'e$1'));
}
