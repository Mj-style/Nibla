// The same arithmetic as value.mjs, but either side may be a matrix: { rows, style }.
// `style` remembers the brackets, so an answer looks like what was written.
import * as v from './value.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';
import { rowReduce } from './linear.mjs';

export const isMatrix = (x) => 'rows' in x;
const sizes = (detail) => new Problem('sizes', detail);
const eachEntry = (a, change) => ({ ...a, rows: a.rows.map((row) => row.map(change)) });

export const negate = (a) => (isMatrix(a) ? eachEntry(a, v.negate) : v.negate(a));

export function add(a, b) {
  if (!isMatrix(a) && !isMatrix(b)) return v.add(a, b);
  if (!isMatrix(a) || !isMatrix(b)) throw sizes('a matrix plus a number');
  if (a.rows.length !== b.rows.length || a.rows[0].length !== b.rows[0].length) throw sizes('adding matrices of different sizes');
  return { ...a, rows: a.rows.map((row, i) => row.map((value, j) => v.add(value, b.rows[i][j]))) };
}
export const subtract = (a, b) => add(a, negate(b));

export function multiply(a, b) {
  if (!isMatrix(a)) return isMatrix(b) ? eachEntry(b, (value) => v.multiply(a, value)) : v.multiply(a, b);
  if (!isMatrix(b)) return multiply(b, a);
  if (a.rows[0].length !== b.rows.length) throw sizes('the columns of the first must match the rows of the second');
  const columns = transpose(b).rows;
  return { ...a, rows: a.rows.map((row) => columns.map((column) => row.map((value, i) => v.multiply(value, column[i])).reduce(v.add))) };
}

export function divide(a, b, assume) {
  if (isMatrix(b)) throw new Problem('unsupported', 'dividing by a matrix');
  return isMatrix(a) ? eachEntry(a, (value) => v.divide(value, b, assume)) : v.divide(a, b, assume);
}

export const transpose = (a) => ({ ...a, rows: a.rows[0].map((_, j) => a.rows.map((row) => row[j])) });

function square(a) {
  if (a.rows.length !== a.rows[0].length) throw sizes('this needs as many rows as columns');
  return a.rows.length;
}
const identity = (n) => Array.from({ length: n }, (_, i) => Array.from({ length: n }, (_, j) => v.fromNumber(i === j ? 1 : 0)));

export function determinant(a) {
  const n = square(a);
  if (a.rows.flat().some(v.hasLetters)) return expand(a.rows);
  const { pivots, product } = rowReduce(a.rows);
  return pivots.length < n ? v.fromNumber(0) : product;
}

/**
 * The determinant by expanding along each row in turn. With letters this beats row
 * reduction, because it never divides. `memo` keeps the smaller determinants, by the
 * columns they use, since each one is needed many times.
 */
function expand(rows, columns = rows.map((_, j) => j), memo = new Map()) {
  if (!columns.length) return v.fromNumber(1);
  const key = columns.join();
  if (!memo.has(key)) {
    const row = rows[rows.length - columns.length];
    const parts = columns.map((column, i) => {
      if (v.isZero(row[column])) return row[column];
      const part = v.multiply(row[column], expand(rows, columns.filter((other) => other !== column), memo));
      return i % 2 ? v.negate(part) : part;
    });
    memo.set(key, parts.reduce(v.add));
  }
  return memo.get(key);
}

export function inverse(a, assume) {
  const n = square(a);
  const beside = identity(n);
  const { rows, pivots, assumed } = rowReduce(a.rows.map((row, i) => [...row, ...beside[i]]), n);
  if (pivots.length < n) throw new Problem('no-inverse', 'the determinant is 0');
  assumed.forEach(assume);
  return { ...a, rows: rows.map((row) => row.slice(n)) };
}

export function reduced(a, assume) {
  const { rows, assumed } = rowReduce(a.rows);
  assumed.forEach(assume);
  return { ...a, rows };
}

export function power(a, exponent, assume) {
  if (!isMatrix(a)) return v.power(a, exponent, assume);
  if (exponent.d !== 1n) throw new Problem('unsupported', 'a root of a matrix');
  const n = square(a);
  if (exponent.n < 0n) return power(inverse(a, assume), q.negate(exponent), assume);
  if (exponent.n > 1000n) throw new Problem('too-big', 'too big to write out');
  let result = { ...a, rows: identity(n) };
  for (let left = exponent.n, square = a; left; left >>= 1n) {
    if (left & 1n) result = multiply(result, square);
    if (left > 1n) square = multiply(square, square);
  }
  return result;
}
