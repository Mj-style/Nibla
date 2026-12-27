// Works out a tree from read.mjs exactly.
import * as v from './value.mjs';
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
        return work(tree.inside);
      case 'negate':
        return v.negate(work(tree.inside));
      case 'add':
        return v.add(work(tree.left), work(tree.right));
      case 'subtract':
        return v.subtract(work(tree.left), work(tree.right));
      case 'multiply':
        return v.multiply(work(tree.left), work(tree.right));
      case 'divide':
        return v.divide(work(tree.left), work(tree.right), assume);
      case 'power':
        return v.power(work(tree.base), fraction(work(tree.exponent)), assume);
      case 'root':
        return v.power(work(tree.inside), q.rational(1n, tree.index ? rootIndex(work(tree.index)) : 2n), assume);
      case 'absolute':
        return v.absolute(work(tree.inside));
      case 'factorial':
        return v.factorial(work(tree.inside));
    }
  } catch (error) {
    // The innermost part that failed is the one to point at.
    if (error instanceof Problem) error.at ??= tree.at;
    throw error;
  }
  throw new Error(`unknown node ${tree.type}`);
}

/** 0.125 as 1/8. */
function fromDecimal(text) {
  const [before, after = ''] = text.split('.');
  return q.rational(BigInt(before + after), 10n ** BigInt(after.length));
}

function fraction(value) {
  const exact = v.asRational(value);
  if (!exact) throw new Problem('unsupported', 'a power that is not a plain number');
  return exact;
}

function rootIndex(value) {
  const index = fraction(value);
  if (index.d !== 1n || index.n < 2n) throw new Problem('unsupported', 'a root that is not 2, 3, 4 and so on');
  return index.n;
}
