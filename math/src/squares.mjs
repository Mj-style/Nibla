// Refuses squares inside squares that would keep Compute Engine busy long after the time is up.
import { Problem } from './problem.mjs';
import * as t from './calculus/tree.mjs';

// Compute Engine multiplies squares of sums out and then tidies up. It doesn't look at the clock while
// it tidies. ((x+1)^2+1)^2 and so on takes 1 second five deep, 4 seconds six deep and 17 seconds seven deep.
const deepestSquares = 5;

const partNames = ['left', 'right', 'base', 'exponent', 'inside', 'index'];
// Squares above and below a line, or inside a root or function, aren't multiplied out together.
const multipliedOut = new Set(['group', 'negate', 'add', 'subtract', 'multiply', 'power']);

function isSum(tree) {
  if (tree.type === 'group') {
    return isSum(tree.inside);
  }
  return tree.type === 'add' || tree.type === 'subtract';
}

/** Whether a tree is something like (x+1)^2. Compute Engine leaves (x+1)^3 as it is. */
function isSquareOfSum(tree) {
  if (tree.type !== 'power' || !isSum(tree.base)) {
    return false;
  }
  const power = t.asFraction(tree.exponent);
  return power !== null && power.d === 1n && power.n === 2n;
}

/** How many squares of sums sit inside each other. Refuses if that is too many anywhere in the tree. */
function countSquares(tree) {
  let deepest = 0;
  for (const name of partNames) {
    if (tree[name]) {
      deepest = Math.max(deepest, countSquares(tree[name]));
    }
  }
  if (!multipliedOut.has(tree.type)) {
    return 0;
  }
  if (isSquareOfSum(tree)) {
    deepest += 1;
  }
  if (deepest > deepestSquares) {
    throw new Problem('too-big', 'too many squares inside each other', tree.at);
  }
  return deepest;
}

/** Checks everything that is differentiated or integrated in a tree. */
export function refuseDeepSquares(tree) {
  for (const node of t.nodes(tree)) {
    if (node.type === 'derivative' || node.type === 'integral') {
      countSquares(node.inside);
    }
  }
}
