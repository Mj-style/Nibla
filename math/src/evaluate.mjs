// Works out a tree from read.mjs exactly.
import * as v from './value.mjs';
import * as m from './matrix.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';

/** `assume` is called with everything that must not be zero for the answer to hold. */
export function evaluate(tree, assume) {
  const work = (node) => evaluate(node, assume);
  try {
    switch (tree.type) {
      case 'number':
        return v.fromRational(fromDecimal(tree.text));
      case 'letter':
      case 'constant':
        return v.fromAtom(tree.name);
      case 'group':
        return bracket(work(tree.inside), tree);
      case 'negate':
        return m.negate(work(tree.inside));
      case 'add':
        return m.add(work(tree.left), work(tree.right));
      case 'subtract':
        return m.subtract(work(tree.left), work(tree.right));
      case 'multiply':
        return m.multiply(work(tree.left), work(tree.right));
      case 'divide':
        return m.divide(work(tree.left), work(tree.right), assume);
      case 'power':
        return power(work(tree.base), tree.exponent, work, assume);
      case 'root':
        return v.power(plain(work(tree.inside)), q.rational(1n, tree.index ? rootIndex(work(tree.index)) : 2n), assume);
      case 'absolute':
        return absolute(work(tree.inside));
      case 'factorial':
        return v.factorial(plain(work(tree.inside)));
      case 'determinant': {
        const inside = work(tree.inside);
        if (!m.isMatrix(inside)) throw new Problem('not-a-matrix', 'the determinant of a number');
        return m.determinant(inside);
      }
      case 'matrix':
        return { rows: tree.rows.map((row) => row.map((entry) => plain(work(entry)))), style: { kind: tree.kind, columns: tree.columns } };
    }
  } catch (error) {
    // The innermost part that failed is the one to point at.
    if (error instanceof Problem) error.at ??= tree.at;
    throw error;
  }
  throw new Error(`unknown node ${tree.type}`);
}

/** Refuses a matrix where only a number makes sense. */
function plain(value) {
  if (m.isMatrix(value)) throw new Problem('unsupported', 'a matrix here');
  return value;
}

/** The brackets around a bare matrix belong to it. Other brackets have done their job. */
function bracket(value, { open, close }) {
  if (!m.isMatrix(value) || value.style.open || !/^(?:matrix|array)$/.test(value.style.kind)) return value;
  return { ...value, style: { ...value.style, open, close } };
}

function power(base, exponent, work, assume) {
  const isTranspose = exponent.type === 'letter' && /^(?:T|\\top)$/.test(exponent.name);
  if (isTranspose && m.isMatrix(base)) return m.transpose(base);
  return m.power(base, fraction(work(exponent)), assume);
}

/** |A| is the determinant when A is a matrix. */
const absolute = (value) => (m.isMatrix(value) ? m.determinant(value) : v.absolute(value));

/** 0.125 as 1/8. */
function fromDecimal(text) {
  const [before, after = ''] = text.split('.');
  return q.rational(BigInt(before + after), 10n ** BigInt(after.length));
}

function fraction(value) {
  const exact = v.asRational(plain(value));
  if (!exact) throw new Problem('unsupported', 'a power that is not a plain number');
  return exact;
}

function rootIndex(value) {
  const index = fraction(value);
  if (index.d !== 1n || index.n < 2n) throw new Problem('unsupported', 'a root that is not 2, 3, 4 and so on');
  return index.n;
}
