// Turns a tree into the LaTeX a student would write: \frac{x^{2}\sin(4x)}{4}.
import { join } from '../write.mjs';
import * as q from '../rational.mjs';
import * as t from './tree.mjs';
import { tick } from './clock.mjs';

const isOne = ({ n, d }) => n === 1n && d === 1n;
const isSum = (tree) => tree.type === 'add' || tree.type === 'subtract';
const strip = (tree) => (tree.type === 'group' ? strip(tree.inside) : tree);

/** A tree as a list of terms to add up, each { sign, tree }. */
function termsOf(tree, sign = 1) {
  tree = strip(tree);
  if (tree.type === 'negate') return termsOf(tree.inside, -sign);
  if (isSum(tree)) return [...termsOf(tree.left, sign), ...termsOf(tree.right, tree.type === 'add' ? sign : -sign)];
  return [{ sign, tree }];
}

const times = (a, b) => t.asFraction(t.multiply(t.fraction(a.n, a.d), t.fraction(b.n, b.d)));
const flip = ({ n, d }) => (n < 0n ? { n: -d, d: -n } : { n: d, d: n });

const isMinus = ({ n }) => n < 0n;
const isEven = ({ n, d }) => d === 1n && n % 2n === 0n;

/** A product as a number in front, and what is above and below the line, each as [base, exponent, exact exponent]. */
function factorsOf(tree) {
  let front = { n: 1n, d: 1n };
  // What was multiplied so far, by how each part is written, so that x times x becomes x^{2}.
  const found = new Map();
  const include = (part, exponent) => {
    // Deep nesting comes through here again and again, for every fraction and bracket around it.
    tick();
    part = strip(part);
    const plain = t.asFraction(part);
    const whole = exponent.d === 1n;
    if (plain?.n && whole && q.abs(exponent.n) < 20n) {
      const { n } = exponent;
      const size = q.abs(n);
      const raised = { n: plain.n ** size, d: plain.d ** size };
      front = times(front, n < 0n ? flip(raised) : raised);
    } else if (part.type === 'negate' && whole) {
      if (!isEven(exponent)) front = times(front, { n: -1n, d: 1n });
      include(part.inside, exponent);
    } else if (part.type === 'multiply' && whole) [part.left, part.right].forEach((side) => include(side, exponent));
    else if (part.type === 'divide' && whole) {
      include(part.left, exponent);
      include(part.right, q.negate(exponent));
    } else if (part.type === 'root' && (!part.index || t.asFraction(part.index))) {
      // The square root of something cubed is that thing to the 3/2.
      const inside = { n: 1n, d: part.index ? t.asFraction(part.index).n : 2n };
      keep(strip(part.inside), times(exponent, inside));
    } else if (part.type === 'power' && whole && t.asFraction(part.exponent) && part.base.name !== 'e') {
      include(part.base, times(exponent, t.asFraction(part.exponent)));
    } else if (part.type === 'power' && isOne(q.multiply(exponent, exponent))) {
      const [base, above] = [strip(part.base), strip(part.exponent)];
      const size = t.asFraction(above);
      if (size) keep(base, times(exponent, size));
      else found.set(`${found.size} ${t.spelled(part)}`, { base, above: exponent.n < 0n && base.name === 'e' ? t.negate(above) : above, exact: null, below: exponent.n < 0n && base.name !== 'e' });
    } else if (isSum(part) && whole && termsOf(part).every(({ sign, tree: term }) => sign < 0 !== isMinus(factorsOf(term).size))) {
      // -x-3 is -(x+3).
      if (!isEven(exponent)) front = times(front, { n: -1n, d: 1n });
      const [first, ...rest] = termsOf(part).map(({ sign, tree: term }) => (sign < 0 ? term : t.negate(term)));
      keep(rest.reduce(t.add, first), exponent);
    } else if (part.type === 'absolute' && isEven(exponent)) include(part.inside, exponent);
    else keep(part, exponent);
  };
  const keep = (base, exponent) => {
    const key = t.spelled(base);
    const before = found.get(key)?.exact;
    const exact = before ? q.add(before, exponent) : exponent;
    // Two roots of a negative number can't be put together, so leave those as they are.
    if (before && (before.d !== 1n || exponent.d !== 1n)) found.set(`${key} ${found.size}`, { base, exact: exponent });
    else if (exact.n === 0n) found.delete(key);
    else found.set(key, { base, exact });
  };
  include(tree, { n: 1n, d: 1n });
  const product = { size: front, above: [], below: [] };
  for (const { base, above, exact, below } of found.values()) {
    if (!exact) product[below ? 'below' : 'above'].push([base, above, null]);
    else {
      const upsideDown = exact.n < 0n;
      const size = upsideDown ? q.negate(exact) : exact;
      product[upsideDown ? 'below' : 'above'].push([base, t.fraction(size.n, size.d), size]);
    }
  }
  return product;
}

const isExponential = ([base, , size]) => base.type === 'constant' && base.name === 'e' && !size;
/** Numbers, then constants, letters, roots, brackets, e to a power, and functions last. */
function rank(factor) {
  const [base, , size] = factor;
  if (isExponential(factor)) return 5;
  if (size?.d > 1n) return base.type === 'number' ? 0 : 3;
  return { number: 0, constant: 1, letter: 2, function: 6 }[base.type] ?? 4;
}
const inOrder = (factors) => factors.toSorted((a, b) => rank(a) - rank(b) || (a[0].type === 'letter' && b[0].type === 'letter' ? (a[0].name < b[0].name ? -1 : 1) : 0));

/** Makes a sum inside a fraction into a sum of fractions, if it has fractions inside too. */
function spread(tree) {
  const { size, above, below } = factorsOf(tree);
  const [base, , exact] = above[0] ?? [];
  if (above.length !== 1 || below.length || size.d === 1n || !isSum(base) || !isOne(exact ?? { n: 0n })) return [{ sign: 1, tree }];
  const inside = termsOf(base);
  if (inside.every((term) => factorsOf(term.tree).size.d === 1n)) return [{ sign: 1, tree }];
  return inside.map(({ sign, tree: term }) => ({ sign, tree: t.multiply(t.fraction(size.n, size.d), term) }));
}

class Writer {
  /** `spell` puts a dot between everything multiplied, for when leaving it out could be misread. */
  constructor(spell) {
    this.spell = spell;
  }

  sum(tree) {
    const terms = termsOf(tree).flatMap((term) => spread(term.tree).map((part) => ({ sign: part.sign * term.sign, tree: part.tree })));
    const written = terms.map(({ sign, tree: term }) => this.term(term, sign));
    // 3-2x reads better than -2x+3.
    if (written.length === 2 && written[0].negative && !written[1].negative) written.reverse();
    return written.map(({ negative, latex }, i) => (negative ? '-' : i ? '+' : '') + latex).join('');
  }

  term(tree, sign) {
    const { size, above, below } = factorsOf(tree);
    const negative = size.n < 0n !== sign < 0;
    const top = this.product(size.n < 0n ? -size.n : size.n, above, size.d > 1n || below.length > 0);
    const bottom = this.product(size.d, below, true);
    return { negative, latex: bottom === '1' ? top : `\\frac{${top}}{${bottom}}` };
  }

  /** `boxed` is whether it stands alone on one side of a fraction, where a single sum needs no brackets. */
  product(size, factors, boxed) {
    const pieces = inOrder(factors).map(([base, exponent, exact]) => this.power(base, exponent, exact, boxed && size === 1n && factors.length === 1));
    if (size !== 1n || !pieces.length) pieces.unshift(String(size));
    if (this.spell) return pieces.join('\\cdot ');
    // 3 times 2^{x} needs its dot.
    return pieces.reduce((text, piece) => (/^\d/.test(piece) ? `${text}\\cdot ${piece}` : join([text, piece])));
  }

  power(base, exponent, exact, alone) {
    if (exact && isOne(exact)) return this.base(base, alone);
    if (exact?.n === 1n) return exact.d === 2n ? `\\sqrt{${this.sum(base)}}` : `\\sqrt[${exact.d}]{${this.sum(base)}}`;
    const above = `^{${this.sum(exponent)}}`;
    if (base.type === 'function' && exact?.d === 1n) return this.call(base, above);
    const simple = base.type === 'letter' || base.type === 'constant' || base.type === 'number';
    return `${simple ? this.base(base) : `(${this.sum(base)})`}${above}`;
  }

  base(tree, alone = false) {
    if (tree.type === 'letter' || tree.type === 'constant') return tree.name;
    if (tree.type === 'number') return tree.text;
    if (tree.type === 'function') return this.call(tree, '');
    if (tree.type === 'absolute') return `\\left|${this.sum(tree.inside)}\\right|`;
    return alone ? this.sum(tree) : `(${this.sum(tree)})`;
  }

  call({ name, inside, base }, above) {
    const below = base ? `_{${this.sum(base)}}` : '';
    const argument = strip(inside);
    const brackets = argument.type === 'absolute' ? this.base(argument) : `(${this.sum(argument)})`;
    return `\\${name}${below}${above}${brackets}`;
  }
}

export const write = (tree, spell = false) => new Writer(spell).sum(tree);
