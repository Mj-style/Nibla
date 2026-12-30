// Finds numbers that make lines true. It may miss some, and it may suggest wrong ones,
// because check.mjs works every line out again with the numbers it is given.
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { lettersIn } from '../read.mjs';
import { coefficients, degree, lettersOf, maybe, substitute, valueOf } from './numbers.mjs';
import { nodes } from './line.mjs';

const half = q.rational(1n, 2n);
const mostBranches = 24;

/**
 * Ways to make every equation true, as { known, free, complete }.
 *
 * `known` gives each letter a value, which may hold letters that can be anything. Those are
 * in `free`, unless `numbers` gives them a number to try. `complete` is false if there may
 * be other solutions. Letters early in `order` are solved for first.
 */
export function solve(equations, order, numbers) {
  const found = [];
  const state = { complete: true, branches: 0 };

  const visit = (left, known, tried) => {
    if (++state.branches > mostBranches) return void (state.complete = false);
    const open = [];
    for (const equation of left) {
      const gap = difference(equation, known);
      if (gap && v.isZero(gap)) continue;
      const letters = gap ? lettersOf(gap) : lettersLeft(equation, known);
      if (!letters.length) {
        // No numbers can make this one true, unless it was only too hard to work out.
        if (!gap) state.complete = false;
        return;
      }
      open.push({ equation, gap, letters: order.filter((letter) => letters.includes(letter)) });
    }
    if (!open.length) return finish(known, tried);

    for (const { gap, letters } of open) {
      if (!gap) continue;
      // With one equation, solve for the letter that was asked for. With more, any easy letter will do.
      for (const letter of open.length > 1 || left.length < equations.length ? letters : letters.slice(0, 1)) {
        const parts = coefficients(gap.top, letter);
        if (!parts || degree(parts) !== 1) continue;
        const [rest, times] = [parts.get(0) ?? v.fromNumber(0), parts.get(1)];
        const answer = v.negate(v.divide(rest, times, () => {}));
        const others = open.map((o) => o.equation);
        // In mgh=mv^2/2, m=0 is only one way. What goes into both parts can be zero instead.
        const shared = v.divide(times, v.fromPolynomial(answer.bottom), () => {});
        if (v.hasLetters(shared)) visit([...others, { value: v.fromPolynomial(shared.top) }], known, tried);
        return visit(others, extend(known, letter, answer), tried);
      }
    }
    const { equation, gap, letters } = open[0];
    if (letters.length > 1) {
      if (!numbers) return void (state.complete = false);
      const letter = letters.at(-1);
      return visit(open.map((o) => o.equation), extend(known, letter, numbers.get(letter)), [...tried, letter]);
    }
    const { roots, complete } = gap ? rootsOf(gap.top, letters[0]) : unfold(equation, letters[0], known);
    state.complete &&= complete;
    for (const root of roots) visit(open.map((o) => o.equation), extend(known, letters[0], root), tried);
  };

  const finish = (known, tried) => {
    const free = order.filter((letter) => !known.has(letter));
    if (numbers) for (const letter of free) known = extend(known, letter, numbers.get(letter));
    if (known) found.push({ known, free: [...free, ...tried] });
  };
  visit(equations, new Map(), []);
  return { found, complete: state.complete };
}

/** Gives a letter its value, and puts it into the values already known. Null if one of those has no value then. */
function extend(known, letter, value) {
  if (!known) return null;
  const add = new Map([[letter, value]]);
  return maybe(() => new Map([...[...known].map(([name, old]) => [name, substitute(old, add)]), [letter, value]]));
}

/** What an equation is off by. An equation is a pair of sides, or a value that must be zero. */
function difference(equation, known) {
  if (!known) return null;
  if (equation.value) return maybe(() => substitute(equation.value, known));
  const [a, b] = equation;
  const [x, y] = [valueOf(a, known), valueOf(b, known)];
  return x && y && maybe(() => v.subtract(x, y));
}

function lettersLeft(equation, known) {
  if (!known || equation.value) return [];
  const [a, b] = equation;
  return [...new Set([...lettersIn(a), ...lettersIn(b)])].flatMap((name) => (known.has(name) ? lettersOf(known.get(name)) : [name]));
}

/** The real numbers where a polynomial in one letter is zero. */
export function rootsOf(polynomial, letter) {
  const parts = coefficients(polynomial, letter);
  if (!parts) return { roots: [], complete: false };
  const at = (n) => parts.get(n) ?? v.fromNumber(0);
  const size = degree(parts);
  const over = (a, b) => v.divide(a, b, () => {});
  const squareRoot = (value) => maybe(() => v.power(value, half));
  if (size === 0) return { roots: [], complete: true };
  if (size === 1) return { roots: [v.negate(over(at(0), at(1)))], complete: true };
  if (size === 2) {
    const inside = v.subtract(v.multiply(at(1), at(1)), v.multiply(v.fromNumber(4), v.multiply(at(2), at(0))));
    const root = squareRoot(inside);
    if (!root) return { roots: [], complete: Boolean(v.asRational(inside)) };
    const twice = v.multiply(v.fromNumber(2), at(2));
    const roots = [root, v.negate(root)].map((r) => over(v.subtract(r, at(1)), twice));
    return { roots: v.isZero(root) ? [roots[0]] : roots, complete: true };
  }
  if ([...parts.keys()].every((n) => n === 0 || n === size)) {
    const value = v.negate(over(at(0), at(size)));
    const root = maybe(() => v.power(value, q.rational(1n, BigInt(size))));
    if (!root) return { roots: [], complete: Boolean(v.asRational(value)) };
    return { roots: size % 2 || v.isZero(root) ? [root] : [root, v.negate(root)], complete: true };
  }
  return byFactors(polynomial, letter, parts, size);
}

const mostTop = 100000n;
function divisors(n) {
  const found = [];
  let tried = 0;
  for (let i = 1n; i * i <= n; i++) {
    tried += 1;
    if (n % i === 0n) {
      found.push(i, n / i);
    }
  }
  // About twenty of these take as long as one step.
  q.spend(tried / 20);
  return found;
}

/** Finds one fraction that works, divides it out, and starts again with what is left. */
function byFactors(polynomial, letter, parts, size) {
  const exact = new Map([...parts].map(([n, part]) => [n, v.asRational(part)]));
  const none = { roots: [], complete: false };
  if ([...exact.values()].includes(null)) return none;
  const lowest = Math.min(...exact.keys());
  const shared = [...exact.values()].reduce((l, { d }) => q.lcm(l, d), 1n);
  const whole = Array.from({ length: size + 1 }, (_, n) => (exact.has(n) ? (exact.get(n).n * shared) / exact.get(n).d : 0n));
  const x = (value) => whole.reduceRight((sum, c) => q.add(q.multiply(sum, value), q.rational(c)), q.zero);
  const divide = (root) => {
    // Synthetic division, highest power first.
    let carried = q.zero;
    const rest = [];
    for (let n = size; n > 0; n--) {
      carried = q.add(q.multiply(carried, root), q.rational(whole[n]));
      rest.unshift(carried);
    }
    const smaller = rest.reduce((sum, c, n) => p.add(sum, p.term(c, [[letter, q.rational(BigInt(n))]])), new Map());
    const others = rootsOf(smaller, letter);
    const fresh = others.roots.filter((r) => !v.equal(r, v.fromRational(root)));
    return { roots: [v.fromRational(root), ...fresh], complete: others.complete };
  };
  if (lowest > 0) return divide(q.zero);
  const [first, last] = [q.abs(whole[size]), q.abs(whole[0])];
  if (first > mostTop || last > mostTop) return none;
  // If top/bottom in lowest terms is a root, then bottom*x-top divides the polynomial, and what is left has
  // whole numbers too. So at x=1, bottom-top divides the polynomial's value, and at x=-1, bottom+top does.
  // For -top/bottom it is the other way around. This rules out nearly every fraction without trying it.
  const atOne = x(q.one).n;
  const atMinusOne = x(q.negate(q.one)).n;
  const divides = (a, b) => a !== 0n && b % a === 0n;
  // About ten pairs take as long as one step, unless those two values are long.
  const cost = 0.1 + (q.bits(atOne) + q.bits(atMinusOne)) / 20000;
  const bottoms = divisors(first);
  for (const top of divisors(last)) {
    q.spend(bottoms.length * cost);
    for (const bottom of bottoms) {
      const root = q.rational(top, bottom);
      const less = root.d - root.n;
      const more = root.d + root.n;
      // 1 itself has nothing to divide by.
      const isOne = less === 0n;
      if (isOne || (divides(less, atOne) && divides(more, atMinusOne))) {
        q.spend(size);
        if (x(root).n === 0n) {
          return divide(root);
        }
      }
      if (isOne || (divides(more, atOne) && divides(less, atMinusOne))) {
        q.spend(size);
        if (x(q.negate(root)).n === 0n) {
          return divide(q.negate(root));
        }
      }
    }
  }
  return none;
}

/** A tree with one letter called something else. */
export const replaceLetter = (tree, name, other) => {
  if (tree === null || typeof tree !== 'object') return tree;
  if (Array.isArray(tree)) return tree.map((part) => replaceLetter(part, name, other));
  if (tree.type === 'letter') return tree.name === name ? { ...tree, name: other } : tree;
  return Object.fromEntries(Object.entries(tree).map(([key, part]) => [key, replaceLetter(part, name, other)]));
};

const unknown = '\\square'; // stands for the root or absolute value while it is being solved for
const replace = (tree, target, by) => {
  if (tree === target) return by;
  if (tree === null || typeof tree !== 'object') return tree;
  if (Array.isArray(tree)) return tree.map((part) => replace(part, target, by));
  return Object.fromEntries(Object.entries(tree).map(([key, part]) => [key, replace(part, target, by)]));
};

/** Solves sqrt(x+2)=x by solving x+2=x^2 instead, and |x|=3 by trying both signs. */
function unfold([a, b], letter, known) {
  const hidden = [...nodes(a), ...nodes(b)].find(
    (node) => (node.type === 'root' || node.type === 'absolute') && [...lettersIn(node)].some((name) => name === letter || known.has(name)),
  );
  const stand = { type: 'letter', name: unknown };
  const gap = hidden && difference([replace(a, hidden, stand), replace(b, hidden, stand)], known);
  const parts = gap && coefficients(gap.top, unknown);
  const inside = hidden && valueOf(hidden.inside, known);
  if (parts && degree(parts) === 1 && inside) {
    const alone = v.negate(v.divide(parts.get(0) ?? v.fromNumber(0), parts.get(1), () => {}));
    const index = hidden.type === 'root' ? (hidden.index ? valueOf(hidden.index, known) : v.fromNumber(2)) : null;
    const power = index && v.asRational(index);
    const without = hidden.type === 'absolute' ? [inside, v.negate(inside)].map((side) => v.subtract(alone, side)) : [v.subtract(v.power(alone, power, () => {}), inside)];
    // The line may also be true where the root is multiplied by zero, as in x\\sqrt{x+2}=2x.
    const answers = [...without, parts.get(1)].map((side) => rootsOf(side.top, letter));
    return { roots: answers.flatMap(({ roots }) => roots), complete: answers.every(({ complete }) => complete) };
  }
  // Otherwise try some whole numbers.
  const roots = [];
  for (let n = -60; n <= 60; n++) {
    const root = v.fromNumber(n);
    const at = difference([a, b], new Map([...known, [letter, root]]));
    if (at && v.isZero(at)) roots.push(root);
  }
  return { roots, complete: false };
}
