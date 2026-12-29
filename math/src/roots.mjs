// Solves one polynomial equation in one unknown, such as x^2-5x+6=0. Real solutions only.
//
// It works in this order, and stops as soon as nothing is left to solve:
//   1. Take out x=0, then use the formula for x or x^2.
//   2. If it is really (x-h)^n = k, take one root.
//   3. If every number in it is a fraction: count the real solutions, take out the ones that
//      are fractions, and split what is left into smaller pieces.
//   4. If only every second (or third...) power is there, solve for x^2 (or x^3...) first.
//
// Every exact solution is put back into the equation, and has to make it exactly true. A cubic
// with no usable exact form gets decimals instead, which are proved right to the last digit.
//
// A polynomial is an array of its coefficients here, lowest power first: x^2-5x+6 is [6, -5, 1].
import * as p from './polynomial.mjs';
import * as q from './rational.mjs';
import * as v from './value.mjs';
import { decimal, fromFraction, signOf } from './decimal.mjs';
import { Problem } from './problem.mjs';
import { write } from './write.mjs';

const nothing = () => {};
const zero = v.fromNumber(0);
const one = v.fromNumber(1);

// A value can't hold the root of a sum, such as sqrt(b^2-4ac). A solution that has one is
// stored with this stand-in for the root, and with what is inside the root next to it.
const standIn = '~';

/**
 * The solutions of polynomial = 0, smallest first when they are all numbers.
 *
 * Each solution is one of these:
 *   { value }                 an exact value
 *   { value, inside, index }  an exact value, where the stand-in is a root of `inside`
 *   { near }                  a decimal as LaTeX, rounded, because there is no simple exact form
 *
 * `assume` is told about values that must not be 0, and `require` about other conditions, as LaTeX.
 */
export function solvePolynomial(polynomial, letter, assume, require) {
  const parts = coefficientsOf(polynomial, letter);
  const last = parts.at(-1);
  if (v.hasLetters(last)) {
    assume(last);
  }
  const notes = { assume, require };
  const solutions = withoutRepeats(solveParts(parts, notes));
  for (const solution of solutions) {
    if (solution.value && !makesZero(parts, solution)) {
      throw new Problem('unsupported', 'a solution that failed its check');
    }
  }
  return inOrder(solutions);
}

/** The highest power of the letter. */
export function highestPower(polynomial, letter) {
  let highest = 0;
  for (const { m } of p.terms(polynomial)) {
    highest = Math.max(highest, Number(p.powerOf(m, letter).n));
  }
  return highest;
}

/** The value in front of each power of the letter, lowest power first. */
function coefficientsOf(polynomial, letter) {
  const parts = [];
  for (let n = 0; n <= highestPower(polynomial, letter); n++) {
    parts.push(new Map());
  }
  for (const { c, m } of p.terms(polynomial)) {
    const n = Number(p.powerOf(m, letter).n);
    const others = m.filter(([atom]) => atom !== letter);
    parts[n] = p.add(parts[n], p.term(c, others));
  }
  const values = [];
  for (const part of parts) {
    values.push(v.fromPolynomial(part));
  }
  return values;
}

// ---- Choosing a method ----

function solveParts(parts, notes) {
  const solutions = [];
  if (v.isZero(parts[0])) {
    solutions.push({ value: zero });
    while (v.isZero(parts[0])) {
      parts = parts.slice(1);
    }
  }
  const degree = parts.length - 1;
  if (degree === 0) {
    return solutions;
  }
  if (degree === 1) {
    solutions.push({ value: v.negate(v.divide(parts[0], parts[1], nothing)) });
    return solutions;
  }
  // 2x^2=8 and ax^2=4a are both x^2=4 once they are divided by the number in front.
  const whole = wholeNumbers(parts);
  if (whole) {
    parts = valuesOf(whole);
  }
  if (degree === 2) {
    return [...solutions, ...quadratic(parts, notes)];
  }

  const centered = center(parts);
  if (centered.step === degree) {
    return [...solutions, ...onePower(centered, notes)];
  }
  if (whole) {
    return [...solutions, ...solveWhole(whole, notes)];
  }
  if (centered.step > 1) {
    return [...solutions, ...bySmallerPower(centered, notes)];
  }
  throw new Problem('unsupported', 'an equation of this power with letters or roots in it');
}

/** ax^2+bx+c = 0, with the quadratic formula. */
function quadratic([c, b, a], notes) {
  // Keeps the number in front above 0, so that the bottom of the answer has no minus sign.
  if (p.content(a.top).n < 0n) {
    [c, b, a] = [v.negate(c), v.negate(b), v.negate(a)];
  }
  const fourTimes = v.multiply(v.fromNumber(4), v.multiply(a, c));
  const underRoot = v.subtract(v.multiply(b, b), fourTimes);
  const twice = v.multiply(v.fromNumber(2), a);
  const middle = v.negate(v.divide(b, twice, nothing));
  const root = nthRoot(underRoot, 2, notes);
  if (!root) {
    return [];
  }
  return around(middle, { ...root, times: v.divide(root.times, twice, nothing) }, 2);
}

/**
 * Moves x so that the second highest power disappears: x^2-2x-4 is (x-1)^2-5.
 * `step` is what every power left is a multiple of. It is 2 for x^4-3x^2+1.
 */
function center(parts) {
  const degree = parts.length - 1;
  const times = v.multiply(v.fromNumber(degree), parts[degree]);
  const middle = v.negate(v.divide(parts[degree - 1], times, nothing));
  const moved = [...parts];
  if (!v.isZero(middle)) {
    // Dividing by x-middle again and again leaves the new coefficients as remainders.
    for (let start = 0; start < degree; start++) {
      for (let n = degree - 1; n >= start; n--) {
        moved[n] = v.add(moved[n], v.multiply(middle, moved[n + 1]));
      }
    }
  }
  let step = 0n;
  for (let n = 1; n <= degree; n++) {
    if (!v.isZero(moved[n])) {
      step = q.gcd(step, BigInt(n));
    }
  }
  return { middle, moved, step: Number(step) };
}

/** a(x-middle)^n + c = 0. */
function onePower({ middle, moved, step }, notes) {
  const power = v.negate(v.divide(moved[0], moved[step], nothing));
  const root = nthRoot(power, step, notes);
  if (!root) {
    return [];
  }
  return around(middle, root, step);
}

/** Solves x^4-5x^2+6=0 as y^2-5y+6=0, and then x^2=y. `whole` is the same equation in whole numbers, if it has them. */
function bySmallerPower({ middle, moved, step }, notes, whole = null) {
  const smaller = [];
  for (let n = 0; n < moved.length; n += step) {
    smaller.push(moved[n]);
  }
  const conditions = new Set();
  const require = (condition) => {
    conditions.add(condition);
    notes.require(condition);
  };
  const solutions = [];
  for (const solution of solveParts(smaller, { ...notes, require })) {
    if (!solution.value || solution.inside) {
      // A root of something that is a root of a sum itself is too much to write out.
      if (whole) {
        return nearSolutions(whole);
      }
      throw new Problem('unsupported', 'roots inside roots');
    }
    const root = nthRoot(solution.value, step, { ...notes, require });
    if (root) {
      solutions.push(...around(middle, root, step));
    }
  }
  // x^2=a or x^2=-2a would need a to be both above and below 0.
  if (conditions.size > 1) {
    throw new Problem('unsupported', 'solutions that need different conditions');
  }
  return solutions;
}

/** middle + root, and for an even root also middle - root. */
function around(middle, { times, inside }, index) {
  const solutions = [];
  const directions = [times];
  if (index % 2 === 0 && !v.isZero(times)) {
    directions.push(v.negate(times));
  }
  for (const direction of directions) {
    if (inside) {
      const value = v.add(middle, v.multiply(direction, v.fromAtom(standIn)));
      solutions.push({ value, inside, index });
    } else {
      solutions.push({ value: v.add(middle, direction) });
    }
  }
  return solutions;
}

// ---- Roots of values ----

const maybe = (work) => {
  try {
    return work();
  } catch (error) {
    if (error instanceof Problem) {
      return null;
    }
    throw error;
  }
};
/** An exact root of a number, or null if a value can't hold it. */
const valueRoot = (value, index) => maybe(() => v.power(value, q.rational(1n, BigInt(index)), nothing));

/**
 * The real root of a value as `times` multiplied by the root of `inside`, or null if there is none.
 * `inside` is null when nothing is left in the root. An even root may come out with the wrong sign
 * when it has letters, such as a for the square root of a^2. That is fine here, because
 * even roots are always used with both signs.
 */
function nthRoot(value, index, notes) {
  if (v.hasLetters(value)) {
    return rootWithLetters(value, index, notes);
  }
  if (v.isZero(value)) {
    return { times: zero, inside: null };
  }
  if (signOf(value) < 0) {
    if (index % 2 === 0) {
      return null;
    }
    const { times, inside } = nthRoot(v.negate(value), index, notes);
    return { times: v.negate(times), inside };
  }
  let exact = valueRoot(value, index);
  if (!exact && index === 2) {
    exact = rootOfSum(value);
  }
  if (exact) {
    return { times: exact, inside: null };
  }
  // sqrt(4+4sqrt(2)) is 2sqrt(1+sqrt(2)).
  const size = p.content(value.top);
  const positive = q.rational(q.abs(size.n), size.d);
  const { outside, inside } = pullOut(positive, index);
  const rest = v.divide(value, v.fromRational(positive), nothing);
  const left = v.multiply(rest, v.fromRational(q.rational(inside)));
  if (v.equal(left, one)) {
    return { times: v.fromRational(outside), inside: null };
  }
  return { times: v.fromRational(outside), inside: left };
}

/** The square root of 3+2sqrt(2) is 1+sqrt(2). Gives null for a sum that has no root like that. */
function rootOfSum(value) {
  if (value.top.size !== 2 || !p.asRational(value.bottom)) {
    return null;
  }
  const plain = value.top.get('');
  if (!plain || plain.c.n < 0n) {
    return null;
  }
  const a = v.fromRational(q.divide(plain.c, p.asRational(value.bottom)));
  const b = v.subtract(value, a);
  // If (sqrt(m) + sqrt(n))^2 = a + b, then m + n = a, and m - n is the square root of a^2 - b^2.
  const gap = v.asRational(v.subtract(v.multiply(a, a), v.multiply(b, b)));
  if (!gap || gap.n < 0n) {
    return null;
  }
  const difference = valueRoot(v.fromRational(gap), 2);
  if (!difference || !v.asRational(difference)) {
    return null;
  }
  const half = v.fromRational(q.rational(1n, 2n));
  const m = valueRoot(v.multiply(half, v.add(a, difference)), 2);
  const n = valueRoot(v.multiply(half, v.subtract(a, difference)), 2);
  if (!m || !n) {
    return null;
  }
  let root = v.add(m, n);
  if (signOf(b) < 0) {
    root = v.subtract(m, n);
  }
  if (!v.equal(v.multiply(root, root), value)) {
    return null;
  }
  return root;
}

/** The root of a fraction above 0, as a fraction outside and a whole number inside: sqrt(8/9) is 2/3 sqrt(2). */
function pullOut({ n, d }, index) {
  const power = BigInt(index);
  q.spend(5000 + (q.bits(n) + q.bits(d)) * index);
  let left = n * d ** (power - 1n);
  let outside = 1n;
  let inside = 1n;
  const take = (prime) => {
    let count = 0n;
    while (left % prime === 0n) {
      left /= prime;
      count += 1n;
    }
    outside *= prime ** (count / power);
    inside *= prime ** (count % power);
  };
  take(2n);
  for (let prime = 3n; prime < 100000n && prime * prime <= left; prime += 2n) {
    take(prime);
  }
  const root = q.wholeRoot(left, index);
  if (root ** power === left) {
    outside *= root;
  }
  else inside *= left;
  return { outside: q.rational(outside, d), inside };
}

function rootWithLetters(value, index, notes) {
  // sqrt(a/b) is sqrt(ab)/b.
  let top = value.top;
  for (let i = 1; i < index; i++) {
    top = p.multiply(top, value.bottom);
  }
  let times = v.divide(one, v.fromPolynomial(value.bottom), nothing);

  const size = p.content(top);
  let negative = size.n < 0n;
  if (negative && index % 2 === 1) {
    times = v.negate(times);
    negative = false;
  }
  const pulled = pullOut(q.rational(q.abs(size.n), size.d), index);
  times = v.multiply(times, v.fromRational(pulled.outside));

  // Letters that are in every term come out next: sqrt(a^3) is a sqrt(a).
  const rest = p.primitive(top);
  const shared = [];
  const outside = [];
  const inside = [];
  for (const atom of p.atoms(rest)) {
    let lowest = null;
    for (const { m } of p.terms(rest)) {
      const power = p.powerOf(m, atom);
      if (lowest === null || q.compare(power, lowest) < 0) {
        lowest = power;
      }
    }
    if (lowest.d !== 1n || lowest.n === 0n) {
      continue;
    }
    shared.push([atom, q.negate(lowest)]);
    outside.push([atom, q.rational(lowest.n / BigInt(index))]);
    inside.push([atom, q.rational(lowest.n % BigInt(index))]);
  }
  times = v.multiply(times, v.fromPolynomial(p.term(q.one, outside)));
  let core = p.multiply(rest, p.term(q.one, shared));
  if (index === 2) {
    const root = squareRootOfPolynomial(core);
    if (root) {
      times = v.multiply(times, v.fromPolynomial(root));
      core = p.number(1);
    }
  }
  let sign = 1n;
  if (negative) {
    sign = -1n;
  }
  const left = p.multiply(core, p.term(q.rational(sign * pulled.inside), inside));

  if (!p.hasLetters(left)) {
    const number = v.fromPolynomial(left);
    if (signOf(number) < 0) {
      // x^2=-a^2 has no solution, unless a is 0.
      if (v.hasLetters(times)) {
        notes.assume(times);
      }
      return null;
    }
    const root = nthRoot(number, index, notes);
    return { times: v.multiply(times, root.times), inside: root.inside };
  }
  if (index % 2 === 0) {
    const always = signEverywhere(left);
    if (always < 0) {
      if (v.hasLetters(times)) {
        notes.assume(times);
      }
      if (!hasPlainTerm(left)) {
        notes.assume(v.fromPolynomial(left));
      }
      return null;
    }
    if (always === 0) {
      notes.require(notNegative(left));
    }
  }
  return { times, inside: v.fromPolynomial(left) };
}

/** 1 if a sum can't be below 0 whatever its letters are, as in a^2+1. -1 if it can't be above 0. 0 if that isn't clear. */
function signEverywhere(polynomial) {
  let sign = 0;
  for (const { c, m } of p.terms(polynomial)) {
    for (const [atom, power] of m) {
      if (p.isLetter(atom) && (power.d !== 1n || power.n % 2n !== 0n)) {
        return 0;
      }
    }
    let mine = 1;
    if (c.n < 0n) {
      mine = -1;
    }
    if (sign !== 0 && sign !== mine) {
      return 0;
    }
    sign = mine;
  }
  return sign;
}
/** Whether one of the terms has no letters. */
function hasPlainTerm(polynomial) {
  for (const { m } of p.terms(polynomial)) {
    if (!m.some(([atom]) => p.isLetter(atom))) {
      return true;
    }
  }
  return false;
}

/** The condition that a sum is 0 or more, as LaTeX: a\ge0 for 4a, and a\le0 for -a. */
function notNegative(polynomial) {
  const size = p.content(polynomial);
  let simple = p.scale(polynomial, q.rational(size.d, q.abs(size.n)));
  if (simple.size === 1) {
    // Pi and roots are above 0, so they don't matter.
    const [{ c, m }] = p.terms(simple);
    simple = p.term(c, m.filter(([atom]) => p.isLetter(atom)));
  }
  let allNegative = true;
  for (const { c } of p.terms(simple)) {
    if (c.n > 0n) {
      allNegative = false;
    }
  }
  if (allNegative) {
    return `${write(v.fromPolynomial(p.negate(simple)))}\\le0`;
  }
  return `${write(v.fromPolynomial(simple))}\\ge0`;
}

/** a-b for a^2-2ab+b^2, or null if it isn't the square of a polynomial in letters. */
function squareRootOfPolynomial(polynomial) {
  for (const { m } of p.terms(polynomial)) {
    for (const [atom, power] of m) {
      if (!p.isLetter(atom) || power.d !== 1n) {
        return null;
      }
    }
  }
  const halfOf = ({ c, m }) => {
    const size = valueRoot(v.fromRational(c), 2);
    if (!size || !v.asRational(size)) {
      return null;
    }
    const powers = [];
    for (const [atom, power] of m) {
      if (power.n % 2n !== 0n) {
        return null;
      }
      powers.push([atom, q.rational(power.n / 2n)]);
    }
    return { c: v.asRational(size), m: powers };
  };
  const highest = halfOf(p.ordered(polynomial)[0]);
  if (!highest) {
    return null;
  }
  let root = p.term(highest.c, highest.m);
  // Each new term has to cancel the highest term that is left, as in long division.
  for (let count = 0; count < polynomial.size; count++) {
    const left = p.subtract(polynomial, p.multiply(root, root));
    if (p.isZero(left)) {
      return root;
    }
    const next = p.ordered(left)[0];
    const powers = new Map(next.m);
    for (const [atom, power] of highest.m) {
      powers.set(atom, q.add(powers.get(atom) ?? q.zero, q.negate(power)));
    }
    for (const power of powers.values()) {
      if (power.n < 0n) {
        return null;
      }
    }
    const size = q.divide(next.c, q.multiply(q.rational(2n), highest.c));
    root = p.add(root, p.term(size, [...powers]));
  }
  return null;
}

// ---- Checking and ordering solutions ----

/** Puts a solution back into the equation, and says whether that comes to exactly 0. */
function makesZero(parts, { value, inside, index }) {
  let sum = zero;
  for (let n = parts.length - 1; n >= 0; n--) {
    sum = v.add(v.multiply(sum, value), parts[n]);
    if (inside) {
      sum = withoutStandIn(sum, inside, index);
    }
  }
  return v.isZero(sum);
}

/** Uses that the stand-in to the power `index` is `inside`, until it has no power that high. */
function withoutStandIn(value, inside, index) {
  let sum = zero;
  for (const { c, m } of p.terms(value.top)) {
    const power = p.powerOf(m, standIn).n;
    const others = m.filter(([atom]) => atom !== standIn);
    const left = p.term(c, [...others, [standIn, q.rational(power % BigInt(index))]]);
    const taken = v.power(inside, q.rational(power / BigInt(index)), nothing);
    sum = v.add(sum, v.multiply(v.fromPolynomial(left), taken));
  }
  return v.divide(sum, v.fromPolynomial(value.bottom), nothing);
}

function withoutRepeats(solutions) {
  const kept = [];
  for (const solution of solutions) {
    let isNew = true;
    for (const other of kept) {
      if (solution.value && other.value && !solution.inside && !other.inside && v.equal(solution.value, other.value)) {
        isNew = false;
      }
    }
    if (isNew) {
      kept.push(solution);
    }
  }
  return kept;
}

/** Smallest first, or as they are if one of them isn't a number. */
function inOrder(solutions) {
  const sizes = new Map();
  for (const solution of solutions) {
    const size = solution.size ?? maybe(() => closeTo(solution));
    if (!size) {
      return solutions;
    }
    sizes.set(solution, size);
  }
  return [...solutions].sort((a, b) => q.compare(sizes.get(a), sizes.get(b)));
}

// ---- Writing solutions ----

/** Splits -b + 2a~ into -b, and the 2a that the stand-in is multiplied by. */
function splitAtStandIn(polynomial) {
  let before = new Map();
  let times = new Map();
  for (const { c, m } of p.terms(polynomial)) {
    const others = m.filter(([atom]) => atom !== standIn);
    if (others.length === m.length) {
      before = p.add(before, p.term(c, m));
    } else {
      times = p.add(times, p.term(c, others));
    }
  }
  return { before, times };
}

/** A solution as LaTeX, without x= in front. */
export function writeSolution({ value, inside, index, near }) {
  if (near) {
    return near;
  }
  if (!inside) {
    return write(value);
  }
  let root = `\\sqrt{${write(inside)}}`;
  if (index > 2) {
    root = `\\sqrt[${index}]{${write(inside)}}`;
  }
  // Whole numbers on both sides of the fraction bar.
  let shared = 1n;
  for (const { c } of p.terms(value.top)) {
    shared = q.lcm(shared, c.d);
  }
  const top = p.scale(value.top, q.rational(shared));
  const bottom = write(v.fromPolynomial(p.scale(value.bottom, q.rational(shared))));
  const parts = splitAtStandIn(top);
  const before = parts.before;
  let times = parts.times;
  let sign = '+';
  if (times.size === 1 && p.terms(times)[0].c.n < 0n) {
    sign = '-';
    times = p.negate(times);
  }
  let front = write(v.fromPolynomial(times));
  if (front === '1') {
    front = '';
  }
  if (times.size > 1) {
    front = `(${front})`;
  }
  const overBottom = (text) => {
    if (bottom === '1') {
      return text;
    }
    return `\\frac{${text}}{${bottom}}`;
  };
  if (!p.isZero(before)) {
    return overBottom(`${write(v.fromPolynomial(before))}${sign}${front}${root}`);
  }
  if (sign === '-') {
    return `-${overBottom(front + root)}`;
  }
  return overBottom(front + root);
}

/** A solution as a decimal, like decimal() in decimal.mjs, or null if it has none. */
export function decimalOf(solution) {
  if (solution.near) {
    return { latex: solution.near, exact: false };
  }
  if (!solution.inside) {
    return maybe(() => decimal(solution.value));
  }
  const close = maybe(() => closeTo(solution));
  if (!close) {
    return null;
  }
  return { ...fromFraction(close), exact: false };
}

const sizeOf = ({ n, d }) => ({ n: q.abs(n), d });

/** A fraction that is within about one part in 10^15 of a solution. Null if it has letters. */
function closeTo({ value, inside, index }) {
  if (!inside) {
    return closeToValue(value);
  }
  if (v.hasLetters(inside)) {
    return null;
  }
  const { before, times } = splitAtStandIn(value.top);
  const bottom = v.fromPolynomial(value.bottom);
  const a = closeToValue(v.divide(v.fromPolynomial(before), bottom, nothing));
  const b = closeToValue(v.divide(v.fromPolynomial(times), bottom, nothing));
  const under = closeToValue(inside);
  if (!a || !b || !under) {
    return null;
  }
  let digits = 60;
  let root = 0n;
  while (root < 10n ** 45n) {
    if (digits > 1000) {
      return null;
    }
    root = q.wholeRoot((under.n * 10n ** BigInt(digits * index)) / under.d, index);
    if (root < 10n ** 45n) {
      digits *= 2;
    }
  }
  const other = q.multiply(b, q.rational(root, 10n ** BigInt(digits)));
  const sum = q.add(a, other);
  // If the two parts nearly cancel, too few digits are left to trust.
  let largest = sizeOf(a);
  if (q.compare(sizeOf(other), largest) > 0) {
    largest = sizeOf(other);
  }
  const smallest = q.multiply(largest, q.rational(1n, 10n ** 30n));
  if (q.compare(sizeOf(sum), smallest) <= 0) {
    return null;
  }
  return sum;
}

/** A fraction with about 50 right digits. Each round finds ten more, from what the last one missed. */
function closeToValue(value) {
  if (v.hasLetters(value)) {
    return null;
  }
  const exact = v.asRational(value);
  if (exact) {
    return exact;
  }
  let total = q.zero;
  let left = value;
  for (let round = 0; round < 5; round++) {
    const [, digits, places = '', power = '0'] = decimal(left).latex.match(/^(-?\d+)(?:\.(\d+))?(?:\\cdot10\^\{(-?\d+)\})?$/);
    const shift = BigInt(power) - BigInt(places.length);
    // The digits are read as one long number, so -0.5 keeps its minus sign.
    const long = BigInt(digits + places);
    let part;
    if (shift < 0n) {
      part = q.rational(long, 10n ** -shift);
    } else {
      part = q.rational(long * 10n ** shift);
    }
    total = q.add(total, part);
    left = v.subtract(left, v.fromRational(part));
  }
  return total;
}

// ---- Equations in whole numbers ----

/** The equation with whole numbers only, if dividing by the number in front leaves nothing but fractions. */
function wholeNumbers(parts) {
  const fractions = [];
  let shared = 1n;
  for (const part of parts) {
    const fraction = v.asRational(v.divide(part, parts.at(-1), nothing));
    if (!fraction) {
      return null;
    }
    fractions.push(fraction);
    shared = q.lcm(shared, fraction.d);
  }
  const whole = [];
  for (const { n, d } of fractions) {
    whole.push((n * shared) / d);
  }
  return withoutCommon(whole);
}

/** Whole numbers as exact values. */
function valuesOf(whole) {
  const values = [];
  for (const c of whole) {
    values.push(v.fromRational(q.rational(c)));
  }
  return values;
}

/** Divides whole numbers by the biggest number that goes into all of them. */
function withoutCommon(whole) {
  let common = 0n;
  for (const c of whole) {
    common = q.gcd(common, c);
  }
  if (common <= 1n) {
    return whole;
  }
  const smaller = [];
  for (const c of whole) {
    smaller.push(c / common);
  }
  return smaller;
}

/** Counts work on whole numbers, so that a huge problem is stopped. */
function spendOn(whole) {
  let length = 0;
  for (const c of whole) {
    length += q.bits(c);
  }
  q.spend(whole.length + length / 200);
}

/** An equation of degree 3 or more, where 0 isn't a solution. */
function solveWhole(whole, notes) {
  whole = withoutRepeatedFactors(whole);
  const places = separate(whole);
  const solutions = [];
  let rest = whole;
  for (const place of places) {
    const fraction = fractionAt(whole, place);
    if (!fraction) {
      continue;
    }
    solutions.push({ value: v.fromRational(fraction) });
    rest = divideWhole(rest, [-fraction.n, fraction.d]);
  }
  // If every real solution is a fraction, what is left has only complex ones.
  if (solutions.length < places.length) {
    solutions.push(...solveRest(rest, notes));
  }
  if (solutions.length !== places.length) {
    throw new Problem('unsupported', 'some solutions were not found');
  }
  return solutions;
}

/** An equation that has no fractions as solutions, and no solution twice. */
function solveRest(whole, notes) {
  if (!separate(whole).length) {
    return [];
  }
  const degree = whole.length - 1;
  const parts = valuesOf(whole);
  if (degree === 2) {
    return quadratic(parts, notes);
  }
  const centered = center(parts);
  if (centered.step === degree) {
    return onePower(centered, notes);
  }
  if (degree === 3) {
    const exact = cubicFormula(centered);
    if (exact) {
      return [exact];
    }
    return nearSolutions(whole);
  }
  const factor = findFactor(whole);
  if (factor) {
    return [...solveRest(factor, notes), ...solveRest(divideWhole(whole, factor), notes)];
  }
  if (centered.step > 1) {
    return bySmallerPower(centered, notes, whole);
  }
  throw new Problem('unsupported', 'an equation that has no formula');
}

/**
 * The one real solution of a cubic, when the cubic formula (Cardano's) gives something short enough
 * to use, such as cbrt(2)+cbrt(4). Null when it doesn't, or when there are three real solutions.
 */
function cubicFormula({ middle, moved }) {
  // t^3 + bt + c = 0, where x is t + middle.
  const b = v.divide(moved[1], moved[3], nothing);
  const c = v.divide(moved[0], moved[3], nothing);
  const third = v.divide(b, v.fromNumber(3), nothing);
  const half = v.divide(c, v.fromNumber(-2), nothing);
  const cube = v.multiply(third, v.multiply(third, third));
  const underRoot = v.add(v.multiply(half, half), cube);
  if (signOf(underRoot) <= 0) {
    return null;
  }
  const root = valueRoot(underRoot, 2);
  if (!root || !v.asRational(root)) {
    return null;
  }
  const first = valueRoot(v.add(half, root), 3);
  const second = valueRoot(v.subtract(half, root), 3);
  if (!first || !second) {
    return null;
  }
  return { value: v.add(middle, v.add(first, second)) };
}

/** a / b for whole coefficients, or null if b doesn't go in evenly. */
function divideWhole(a, b) {
  const left = [...a];
  const answer = [];
  const last = b.at(-1);
  for (let shift = a.length - b.length; shift >= 0; shift--) {
    spendOn(left);
    const top = left[shift + b.length - 1];
    if (top % last !== 0n) {
      return null;
    }
    const times = top / last;
    answer.unshift(times);
    for (let n = 0; n < b.length; n++) {
      left[shift + n] -= times * b[n];
    }
  }
  for (const c of left) {
    if (c !== 0n) {
      return null;
    }
  }
  return answer;
}

/** What is left of a after taking out b, times some number above 0. An empty array is 0. */
function remainder(a, b) {
  let left = [...a];
  const size = q.abs(b.at(-1));
  let sign = 1n;
  if (b.at(-1) < 0n) {
    sign = -1n;
  }
  while (left.length >= b.length) {
    spendOn(left);
    const times = sign * left.at(-1);
    const shift = left.length - b.length;
    for (let n = 0; n < left.length; n++) {
      left[n] *= size;
    }
    for (let n = 0; n < b.length; n++) {
      left[shift + n] -= times * b[n];
    }
    while (left.length && left.at(-1) === 0n) {
      left.pop();
    }
    left = withoutCommon(left);
  }
  return left;
}

function slopeOf(whole) {
  const slope = [];
  for (let n = 1; n < whole.length; n++) {
    slope.push(whole[n] * BigInt(n));
  }
  return withoutCommon(slope);
}

/** (x-1)^2(x+3) becomes (x-1)(x+3), which has the same solutions. */
function withoutRepeatedFactors(whole) {
  // A factor that is there twice is also in the slope, so Euclid's method finds it.
  let a = whole;
  let b = slopeOf(whole);
  while (b.length) {
    [a, b] = [b, remainder(a, b)];
  }
  if (a.length === 1) {
    return whole;
  }
  return withoutCommon(divideWhole(whole, withoutCommon(a)));
}

/** -1, 0 or 1 for the polynomial at the fraction n/d. */
function signAt(whole, { n, d }) {
  spendOn(whole);
  q.spend((whole.length * whole.length * (q.bits(n) + q.bits(d))) / 2000);
  let sum = 0n;
  let scale = 1n;
  for (let i = whole.length - 1; i >= 0; i--) {
    sum = sum * n + whole[i] * scale;
    scale *= d;
  }
  if (sum === 0n) {
    return 0;
  }
  if (sum < 0n) {
    return -1;
  }
  return 1;
}

const between = (a, b) => q.divide(q.add(a, b), q.rational(2n));

/**
 * Finds a range for each real solution, with exactly one solution in each. Nothing can be missed:
 * Sturm's theorem (1829) counts the solutions between two numbers exactly. A range leaves
 * out its low end but not its high end. No solution may be there twice.
 */
function separate(whole) {
  const chain = [whole, slopeOf(whole)];
  while (chain.at(-1).length > 1) {
    const next = remainder(chain.at(-2), chain.at(-1));
    if (!next.length) {
      break;
    }
    for (let n = 0; n < next.length; n++) {
      next[n] = -next[n];
    }
    chain.push(next);
  }
  const signChanges = (place) => {
    let count = 0;
    let before = 0;
    for (const polynomial of chain) {
      const sign = signAt(polynomial, place);
      if (sign !== 0 && before !== 0 && sign !== before) {
        count += 1;
      }
      if (sign !== 0) {
        before = sign;
      }
    }
    return count;
  };
  // No solution is further from 0 than this (Cauchy's bound).
  let largest = 0n;
  for (const c of whole) {
    if (q.abs(c) > largest) {
      largest = q.abs(c);
    }
  }
  const end = 1n << BigInt((largest / q.abs(whole.at(-1)) + 2n).toString(2).length);
  const [low, high] = [q.rational(-end), q.rational(end)];
  const found = [];
  const waiting = [{ low, high, before: signChanges(low), after: signChanges(high) }];
  while (waiting.length) {
    const range = waiting.pop();
    const count = range.before - range.after;
    if (count === 0) {
      continue;
    }
    if (count === 1) {
      found.push({ low: range.low, high: range.high });
      continue;
    }
    const middle = between(range.low, range.high);
    const changes = signChanges(middle);
    // The lower half goes on last, so that it comes off first.
    waiting.push({ ...range, low: middle, before: changes }, { ...range, high: middle, after: changes });
  }
  return found;
}

/** Halves a range with one solution in it. When the solution is found exactly, both ends become it. */
function narrow(whole, { low, high }) {
  if (q.compare(low, high) === 0) {
    return { low, high };
  }
  const atHigh = signAt(whole, high);
  if (atHigh === 0) {
    return { low: high, high };
  }
  const middle = between(low, high);
  const atMiddle = signAt(whole, middle);
  if (atMiddle === 0) {
    return { low: middle, high: middle };
  }
  // The sign changes only at the solution.
  if (atMiddle === atHigh) {
    return { low, high: middle };
  }
  return { low: middle, high };
}

/** The solution in this range if it is a fraction, and otherwise null. */
function fractionAt(whole, place) {
  // The bottom of the fraction goes into the first coefficient. So once the range is short enough,
  // only one fraction is possible, and there is no need to try them all.
  const first = q.abs(whole.at(-1));
  const times = q.rational(first);
  while (q.compare(q.multiply(q.add(place.high, q.negate(place.low)), times), q.one) >= 0) {
    place = narrow(whole, place);
  }
  const { n, d } = q.multiply(place.high, times);
  // The biggest whole number that isn't above n/d.
  let down = n / d;
  if (n < 0n && n % d !== 0n) {
    down -= 1n;
  }
  const candidate = q.rational(down, first);
  const isInside = q.compare(candidate, place.low) > 0 || q.compare(candidate, place.high) === 0;
  if (isInside && signAt(whole, candidate) === 0) {
    return candidate;
  }
  return null;
}

/** Every real solution as a decimal. */
function nearSolutions(whole) {
  const solutions = [];
  for (let place of separate(whole)) {
    // When both ends round to the same ten digits, so does the solution between them.
    while (fromFraction(place.low).latex !== fromFraction(place.high).latex) {
      place = narrow(whole, place);
    }
    solutions.push({ near: fromFraction(place.high).latex, size: place.high });
  }
  return solutions;
}

// ---- Splitting into factors ----

const mostToSplit = 10;

/**
 * A factor with whole coefficients, or null if none is found. Ordinary decimals suggest it: they give
 * every solution, complex ones too, and a factor is a few of the solutions multiplied together.
 * Exact division then decides, so a bad guess can't cause a wrong answer.
 */
function findFactor(whole) {
  const degree = whole.length - 1;
  if (degree > mostToSplit) {
    return null;
  }
  const all = complexSolutions(whole.map(Number));
  if (!all) {
    return null;
  }
  const last = Number(whole.at(-1));

  // `product` is the factor so far, as pairs of a real and an imaginary part.
  const extend = (product, from, size) => {
    if (size === 0) {
      const guess = [];
      for (const [real, imaginary] of product) {
        const near = Math.round(real);
        if (!Number.isFinite(real) || Math.abs(real - near) + Math.abs(imaginary) > 1e-3 + Math.abs(real) * 1e-9) {
          return null;
        }
        guess.push(BigInt(near));
      }
      const factor = withoutCommon(guess);
      if (divideWhole(whole, factor)) {
        return factor;
      }
      return null;
    }
    for (let i = from; i <= all.length - size; i++) {
      q.spend(product.length);
      const [a, b] = all[i];
      const longer = [];
      for (let n = 0; n <= product.length; n++) {
        const [real, imaginary] = product[n - 1] ?? [0, 0];
        const [c, d] = product[n] ?? [0, 0];
        longer.push([real - (c * a - d * b), imaginary - (c * b + d * a)]);
      }
      const factor = extend(longer, i + 1, size - 1);
      if (factor) {
        return factor;
      }
    }
    return null;
  };
  for (let size = 2; size <= degree / 2; size++) {
    const factor = extend([[last, 0]], 0, size);
    if (factor) {
      return factor;
    }
  }
  return null;
}

/** Every solution as an ordinary decimal, real and imaginary part, with the Durand-Kerner method. Null if it fails. */
function complexSolutions(numbers) {
  const degree = numbers.length - 1;
  const scaled = [];
  for (const c of numbers) {
    const number = c / numbers[degree];
    if (!Number.isFinite(number)) {
      return null;
    }
    scaled.push(number);
  }
  let radius = 0;
  for (let n = 0; n < degree; n++) {
    radius = Math.max(radius, Math.abs(scaled[n]) ** (1 / (degree - n)));
  }
  const found = [];
  for (let i = 0; i < degree; i++) {
    const angle = (2 * Math.PI * i) / degree + 0.4;
    found.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
  }
  for (let round = 0; round < 500; round++) {
    q.spend(degree);
    let moved = 0;
    for (let i = 0; i < degree; i++) {
      const [x, y] = found[i];
      let [real, imaginary] = [1, 0];
      for (let n = degree - 1; n >= 0; n--) {
        [real, imaginary] = [real * x - imaginary * y + scaled[n], real * y + imaginary * x];
      }
      // Divide by the distance to every other guess, so that no two end up on the same solution.
      for (let j = 0; j < degree; j++) {
        if (j === i) {
          continue;
        }
        const [a, b] = [x - found[j][0], y - found[j][1]];
        const size = a * a + b * b;
        [real, imaginary] = [(real * a + imaginary * b) / size, (imaginary * a - real * b) / size];
      }
      found[i] = [x - real, y - imaginary];
      moved = Math.max(moved, Math.abs(real) + Math.abs(imaginary));
    }
    if (moved < radius * 1e-15) {
      break;
    }
  }
  return found;
}
