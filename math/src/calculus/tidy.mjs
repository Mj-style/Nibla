// Small changes that make an answer read better without changing its value.
import * as t from './tree.mjs';
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import { evaluate } from '../evaluate.mjs';
import { Problem } from '../problem.mjs';

/** Whether a tree is above 0 for every number. False if it can't easily tell. */
function isPositive(tree) {
  if (tree.type === 'group') return isPositive(tree.inside);
  if (tree.type === 'power' && tree.base.name === 'e') return true;
  if (tree.type === 'add' && [tree.left, tree.right].every(isPositive)) return true;
  let value;
  try {
    value = evaluate(tree);
  } catch (error) {
    if (error instanceof Problem) return false;
    throw error;
  }
  if (p.asRational(value.bottom)?.n !== 1n) return false;
  const names = [...p.atoms(value.top)];
  if (!names.length) return p.asRational(value.top).n > 0n;
  // ax^2+bx+c never reaches 0 when a > 0 and b^2 < 4ac.
  if (names.length !== 1 || !p.isLetter(names[0])) return false;
  const parts = [q.zero, q.zero, q.zero];
  for (const { c, m } of p.terms(value.top)) {
    const { n, d } = p.powerOf(m, names[0]);
    if (d !== 1n || n < 0n || n > 2n) return false;
    parts[Number(n)] = c;
  }
  const [c, b, a] = parts;
  return a.n > 0n && q.compare(q.multiply(b, b), q.multiply(q.rational(4n), q.multiply(a, c))) < 0;
}

/** ln|x^2+6| is just ln(x^2+6). */
export const tidy = (tree) => t.rewrite(tree, (node) => (node.type === 'absolute' && isPositive(node.inside) ? node.inside : node));
