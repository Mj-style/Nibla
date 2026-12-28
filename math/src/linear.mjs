// Row reduction on exact values.
import * as v from './value.mjs';

const size = (value) => value.top.size + value.bottom.size;

/**
 * Reduces rows until each pivot is 1 and is alone in its column.
 * Pivots with letters might be zero for some values of them, so the answer only
 * holds where `assumed` aren't zero. Pivots without letters are used first.
 * `product` is the pivots multiplied together, which is the determinant of a
 * square matrix that has a pivot in every row.
 */
export function rowReduce(matrix, columns = matrix[0]?.length ?? 0) {
  const rows = matrix.map((row) => [...row]);
  const pivots = [];
  const assumed = [];
  let product = v.fromNumber(1);
  for (let column = 0; column < columns && pivots.length < rows.length; column++) {
    const at = pivots.length;
    const choices = rows.slice(at).filter((row) => !v.isZero(row[column]));
    if (!choices.length) continue;
    const cost = (row) => (v.hasLetters(row[column]) ? 1000 : 0) + size(row[column]);
    const best = choices.reduce((a, b) => (cost(b) < cost(a) ? b : a));
    const pivot = best[column];
    if (v.hasLetters(pivot)) assumed.push(pivot);
    // Swapping two rows flips the sign of the determinant.
    product = v.multiply(product, best === rows[at] ? pivot : v.negate(pivot));
    rows[rows.indexOf(best)] = rows[at];
    rows[at] = best.map((value) => v.divide(value, pivot, () => {}));
    rows.forEach((row, i) => {
      if (i === at || v.isZero(row[column])) return;
      const times = row[column];
      rows[i] = row.map((value, j) => v.subtract(value, v.multiply(times, rows[at][j])));
    });
    pivots.push(column);
  }
  // When the first columns form a square with a pivot in every row, all that matters
  // is that its determinant isn't 0. That holds even where a single pivot is 0,
  // because reducing in another order gives the same answer.
  const isFull = pivots.length === rows.length && pivots.every((column, i) => column === i);
  return { rows, pivots, product, assumed: isFull && assumed.length ? [product] : assumed };
}
