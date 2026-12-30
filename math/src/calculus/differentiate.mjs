// The derivative of a tree, by the rules in any textbook and without tidying up.
//
// It's here to check Compute Engine's answers, which are tidier. The two share no code.
import { Problem } from '../problem.mjs';
import * as t from './tree.mjs';

const { add, call, divide, multiply, negate, number, one, power, square, subtract } = t;

// The derivative of each function at u, to be multiplied by the derivative of u.
const outer = {
  sin: (u) => call('cos', u),
  cos: (u) => negate(call('sin', u)),
  tan: (u) => square(call('sec', u)),
  sec: (u) => multiply(call('sec', u), call('tan', u)),
  csc: (u) => negate(multiply(call('csc', u), call('cot', u))),
  cot: (u) => negate(square(call('csc', u))),
  arcsin: (u) => divide(one, t.root(subtract(one, square(u)))),
  arccos: (u) => negate(divide(one, t.root(subtract(one, square(u))))),
  arctan: (u) => divide(one, add(one, square(u))),
  sinh: (u) => call('cosh', u),
  cosh: (u) => call('sinh', u),
  tanh: (u) => divide(one, square(call('cosh', u))),
  ln: (u) => divide(one, u),
};

export function differentiate(tree, x) {
  const d = (part) => differentiate(part, x);
  if (tree.type === 'letter' && tree.name === x) return one;
  if (!t.has(tree, x)) return t.zero;
  switch (tree.type) {
    case 'group':
      return d(tree.inside);
    case 'negate':
      return negate(d(tree.inside));
    case 'add':
    case 'subtract':
      return { type: tree.type, left: d(tree.left), right: d(tree.right) };
    case 'multiply':
      if (!t.has(tree.left, x)) return multiply(tree.left, d(tree.right));
      if (!t.has(tree.right, x)) return multiply(d(tree.left), tree.right);
      return add(multiply(d(tree.left), tree.right), multiply(tree.left, d(tree.right)));
    case 'divide':
      if (!t.has(tree.right, x)) return divide(d(tree.left), tree.right);
      return divide(subtract(multiply(d(tree.left), tree.right), multiply(tree.left, d(tree.right))), square(tree.right));
    case 'root': {
      const index = tree.index ?? number(2n);
      return divide(multiply(d(tree.inside), tree), multiply(index, tree.inside));
    }
    case 'power': {
      const { base, exponent } = tree;
      if (!t.has(exponent, x)) return multiply(multiply(exponent, power(base, subtract(exponent, one))), d(base));
      const byExponent = multiply(multiply(tree, call('ln', base)), d(exponent));
      if (!t.has(base, x)) return byExponent;
      return add(byExponent, multiply(multiply(exponent, power(base, subtract(exponent, one))), d(base)));
    }
    case 'absolute':
      return divide(multiply(tree.inside, d(tree.inside)), tree);
    case 'function':
      if (tree.name === 'log') return d(divide(call('ln', tree.inside), call('ln', tree.base)));
      return multiply(outer[tree.name](tree.inside), d(tree.inside));
  }
  throw new Problem('unsupported', 'a derivative of this', tree.at);
}
