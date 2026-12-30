// Refuses products of sums that would keep Compute Engine busy long after the time is up.
import { Problem } from './problem.mjs';
import * as t from './calculus/tree.mjs';

// Compute Engine multiplies squares and products of sums out and then tidies up. It doesn't look at the
// clock while it tidies. On a laptop, size 32 took about 3 seconds, and size 64 up to 28 seconds.
const largestSize = 32;

const partNames = ['left', 'right', 'base', 'exponent', 'inside', 'index'];

function isSquare(tree) {
  const power = t.asFraction(tree.exponent);
  return power !== null && power.d === 1n && power.n === 2n;
}

/** Whether squaring this multiplies a sum out, as in (x+1)^2, (-(x+1))^2 or (2(x+1))^2. */
function holdsSum(tree) {
  if (tree.type === 'group' || tree.type === 'negate') {
    return holdsSum(tree.inside);
  }
  if (tree.type === 'divide') {
    return holdsSum(tree.left);
  }
  if (tree.type === 'multiply') {
    return holdsSum(tree.left) || holdsSum(tree.right);
  }
  return tree.type === 'add' || tree.type === 'subtract';
}

/**
 * About how large a tree gets when it is multiplied out. A sum such as x+1 has size 1. Squaring doubles the
 * size, and multiplying two sums adds their sizes and 1 more. Refuses if any part gets too large.
 */
function sizeOf(tree) {
  const sizes = {};
  for (const name of partNames) {
    sizes[name] = 0;
    if (tree[name]) {
      sizes[name] = sizeOf(tree[name]);
    }
  }
  // Powers other than squares, roots and functions stay as they are, so what is in them doesn't count.
  let size = 0;
  if (tree.type === 'group' || tree.type === 'negate') {
    size = sizes.inside;
  } else if (tree.type === 'add' || tree.type === 'subtract') {
    size = Math.max(1, sizes.left, sizes.right);
  } else if (tree.type === 'multiply') {
    size = sizes.left + sizes.right;
    if (sizes.left > 0 && sizes.right > 0) {
      size += 1;
    }
  } else if (tree.type === 'divide' && t.asFraction(tree.right) !== null) {
    size = sizes.left;
  } else if (tree.type === 'power' && isSquare(tree)) {
    size = sizes.base;
    if (holdsSum(tree.base)) {
      size *= 2;
    }
  }
  if (size > largestSize) {
    throw new Problem('too-big', 'too many sums multiplied together', tree.at);
  }
  return size;
}

/** Checks everything that is differentiated or integrated in a tree. */
export function refuseLargeProducts(tree) {
  for (const node of t.nodes(tree)) {
    if (node.type === 'derivative' || node.type === 'integral') {
      sizeOf(node.inside);
    }
  }
}
