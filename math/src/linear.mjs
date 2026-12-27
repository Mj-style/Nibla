// Row reduction on exact values.
import * as v from './value.mjs';

const size = (value) => value.top.size + value.bottom.size;

/**
 * Reduces rows until each pivot is 1 and is alone in its column.
 * Pivots with letters might be zero for some values of them, so the answer only
 * holds where `assumed` aren't zero. Pivots without letters are used first.
 */
export function rowReduce(matrix, columns = matrix[0].length) {
  const rows = matrix.map((row) => [...row]);
  const pivots = [];
  const assumed = [];
  for (let column = 0; column < columns && pivots.length < rows.length; column++) {
    const at = pivots.length;
    const choices = rows.slice(at).filter((row) => !v.isZero(row[column]));
    if (!choices.length) continue;
    const cost = (row) => (v.hasLetters(row[column]) ? 1000 : 0) + size(row[column]);
    const best = choices.reduce((a, b) => (cost(b) < cost(a) ? b : a));
    const pivot = best[column];
    if (v.hasLetters(pivot)) assumed.push(pivot);
    rows[rows.indexOf(best)] = rows[at];
    rows[at] = best.map((value) => v.divide(value, pivot, () => {}));
    rows.forEach((row, i) => {
      if (i === at || v.isZero(row[column])) return;
      const times = row[column];
      rows[i] = row.map((value, j) => v.subtract(value, v.multiply(times, rows[at][j])));
    });
    pivots.push(column);
  }
  return { rows, pivots, assumed };
}
