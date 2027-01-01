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
import { approximate, decimal, fromFraction, signOf } from './decimal.mjs';
import { Problem } from './problem.mjs';
import { divideWhole, findFactor, fractionAt, narrow, separate, withoutCommon, withoutRepeatedFactors } from './whole.mjs';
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
 *   { near }                  a range around a solution that has no simple exact form. Only its
 *                             decimal can be shown
 *
 * Each also gets a `decimal`, like the ones from decimal() in decimal.mjs, or null if it has none.
 *
 * `assume` is told about values that must not be 0, and `require` about other conditions, as LaTeX.
 * `isForbidden` says whether a rounded decimal is a value that the unknown may not have.
 */
export function solvePolynomial(polynomial, letter, assume, require, isForbidden = () => false) {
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
  tellApart(solutions, isForbidden);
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

// ---- Unknowns under a division ----

/**
 * Takes every solution out of polynomial = 0 that makes one of the `forbidden` polynomials 0.
 * Both sides are polynomials in the letter, and any other letters are fixed numbers.
 *
 * A solution of both is a solution of their greatest common divisor, so dividing that out until
 * there is none left removes exactly the forbidden ones. Example: x^2-3x+2 = 0 with x-1 forbidden
 * shares x-1, which leaves x-2 = 0.
 *
 * With other letters there may be a shared solution only for some of their values. The resultant
 * is 0 exactly then, so `assume` is told about it: x-a = 0 with x-1 forbidden needs a-1 != 0.
 * Dividing can leave an extra letter in front, such as a(x-2) = 0. It says nothing about the
 * equation, so it is taken out again (see withoutContent) before it can become a condition.
 *
 * Gives back:
 *   polynomial   what is left to solve
 *   degree       its highest power of the letter
 *   wasFree      whether the letter was already gone before anything was taken out
 *   isForbidden  says whether a rounded decimal is a forbidden value
 */
export function withoutForbidden(polynomial, forbidden, letter, assume) {
  const assumeLetters = (value) => {
    if (v.hasLetters(value)) {
      assume(factorsOnce(value));
    }
  };
  const start = denseParts(polynomial, letter);
  const bottoms = [];
  for (const bottom of forbidden) {
    bottoms.push(denseParts(bottom, letter));
  }

  let parts = start;
  let content = one;
  if (start.length > 1) {
    ({ parts, content } = withoutContent(start));
  }
  parts = withoutShared(parts, bottoms);
  let apart = null;
  if (parts.length > 1) {
    apart = keptApart(parts, bottoms, letter);
  }
  if (!apart) {
    // Where k is 0, k(x+1) on the bottom leaves no solution, and there was none already.
    for (const bottom of bottoms) {
      content = withoutFactorsOf(content, withoutContent(bottom).content);
    }
    checkNeeded(content, start, bottoms, 0);
    apart = [];
  }
  // k(x-1) = 0 is true for every x when k is 0.
  for (const condition of [content, ...apart]) {
    assumeLetters(condition);
  }
  return {
    polynomial: joinParts(parts, letter).top,
    degree: parts.length - 1,
    wasFree: start.length === 1,
    isForbidden: (latex) => {
      const number = readDecimal(latex);
      return bottoms.some((bottom) => v.isZero(valueAt(bottom, number)));
    },
  };
}

/** Divides out every solution that makes one of the bottoms 0. */
function withoutShared(parts, bottoms) {
  for (const bottom of bottoms) {
    let shared = sharedDivisor(parts, bottom);
    while (shared.length > 1) {
      parts = quotientOf(parts, shared);
      shared = sharedDivisor(parts, bottom);
    }
  }
  return parts;
}

/**
 * The values that must not be 0, so that no solution of parts = 0 makes one of the bottoms 0.
 * Here they have no solution in common yet, except perhaps for some values of the other letters.
 * Gives null if parts = 0 has no solutions, because then there is nothing to keep apart.
 */
function keptApart(parts, bottoms, letter) {
  const withLetters = [];
  for (const bottom of bottoms) {
    if (parts.some(v.hasLetters) || bottom.some(v.hasLetters)) {
      withLetters.push(bottom);
    }
  }
  if (!withLetters.length) {
    return [];
  }
  const assumed = [];
  const solutions = solvePolynomial(joinParts(parts, letter).top, letter, (value) => assumed.push(value), nothing);
  for (const value of assumed) {
    // Where the bottom of a solution is 0, that solution has no value. So then the condition is needed.
    let left = v.fromPolynomial(value.top);
    for (const solution of solutions) {
      left = withoutFactorsOf(left, v.fromPolynomial(solution.value.bottom));
    }
    checkNeeded(left, parts, bottoms, solutions.length);
  }
  if (!solutions.length) {
    return null;
  }
  const conditions = [];
  const answer = eachOnce(parts);
  const realAnswer = onlyReal(answer, letter, solutions.length);
  for (const bottom of withLetters) {
    // k(x+1) is 0 for every x when k is 0.
    const split = withoutContent(bottom);
    conditions.push(split.content);
    const divisor = eachOnce(split.parts);
    // The resultant also sees complex solutions. Those don't matter, so one side must have none.
    if (realAnswer) {
      conditions.push(resultant(realAnswer, divisor));
      continue;
    }
    const realDivisor = onlyReal(divisor, letter, null);
    if (!realDivisor) {
      throw new Problem('unsupported', 'telling whether a solution can make a bottom zero');
    }
    conditions.push(resultant(answer, realDivisor));
  }
  for (const condition of conditions) {
    // A resultant is a polynomial, so letters under it are a factor that failed to cancel.
    if (p.hasLetters(condition.bottom)) {
      throw new Problem('unsupported', 'letters and roots in what is divided by');
    }
  }
  return conditions;
}

/**
 * Refuses, unless it can show that the condition "value is not 0" is needed. It is needed if the
 * answer, which has `count` solutions, is wrong once the value is 0.
 *
 * x^2+a^2 = 0 has no solution while a isn't 0. With a = 0 it has x = 0, so the condition is needed.
 * But if x is also on the bottom, x = 0 isn't allowed, and there is no solution with a = 0 either.
 *
 * To find out, this puts numbers in for the letters that make the value 0, and solves what is left.
 * Ordinary numbers go first. In a(x^2+1)/(bx+1) = 0 they show what a = 0 does by itself. But a^2+b^2
 * is 0 only when a and b both are, so after those it tries 0, 1 and -1.
 */
function checkNeeded(value, parts, bottoms, count) {
  const names = lettersIn([value]);
  // A sum such as a^2+1 is never 0, so that condition leaves nothing out.
  if (!names.length || (signEverywhere(value.top) !== 0 && hasPlainTerm(value.top))) {
    return;
  }
  const numbers = new Map();
  for (const name of lettersIn([value, ...parts, ...bottoms.flat()])) {
    // 20/13, 21/13, 23/13...: numbers that nobody writes, so nothing else is special about them.
    numbers.set(name, v.fromRational(q.rational(20n + BigInt(numbers.size) * BigInt(numbers.size + 1) / 2n, 13n)));
  }
  let isShown = false;
  for (const name of names) {
    const others = names.filter((other) => other !== name);
    const places = zerosFor(value, name, others, numbers);
    if (!places) {
      throw new Problem('unsupported', 'telling whether a condition is needed');
    }
    for (const place of places) {
      if (!isWrongAt(parts, bottoms, place, count)) {
        throw new Problem('unsupported', 'telling whether a condition is needed');
      }
      isShown = true;
    }
    if (!places.length && names.length === 1) {
      // It is never 0, so the condition leaves nothing out.
      return;
    }
  }
  if (!isShown) {
    throw new Problem('unsupported', 'telling whether a condition is needed');
  }
}

/**
 * Numbers for all the letters that make the value 0, found by solving for the letter `name`. An
 * empty list if there are none for any of the numbers tried, and null if they can't be written exactly.
 */
function zerosFor(value, name, others, numbers) {
  const choices = 4 ** others.length;
  for (let choice = 0; choice < choices; choice++) {
    const tried = new Map(numbers);
    let left = choice;
    for (const other of others) {
      if (left % 4 > 0) {
        tried.set(other, v.fromNumber([0, 1, -1][(left % 4) - 1]));
      }
      left = Math.floor(left / 4);
    }
    tried.delete(name);
    const equation = withNumbers(value, tried).top;
    if (highestPower(equation, name) === 0) {
      continue;
    }
    const zeros = maybe(() => solvePolynomial(equation, name, nothing, nothing));
    if (!zeros) {
      return null;
    }
    const places = [];
    for (const zeroAt of zeros) {
      if (!zeroAt.value || zeroAt.inside) {
        return null;
      }
      places.push(new Map(tried).set(name, zeroAt.value));
    }
    if (places.length) {
      return places;
    }
  }
  return [];
}

/**
 * Whether parts = 0, with these numbers in it, can't have the `count` solutions of the answer. That
 * is so if it has more, or none at all. Just fewer is no proof, because x=a and x=-a can be the same.
 */
function isWrongAt(parts, bottoms, numbers, count) {
  const putIn = (values) => {
    const left = [];
    for (const value of values) {
      left.push(withNumbers(value, numbers));
    }
    while (left.length && v.isZero(left.at(-1))) {
      left.pop();
    }
    return left;
  };
  const bottomsLeft = [];
  for (const bottom of bottoms) {
    bottomsLeft.push(putIn(bottom));
  }
  // A bottom that is 0 for every x allows no solution at all.
  if (bottomsLeft.some((bottom) => !bottom.length)) {
    return count > 0;
  }
  const top = putIn(parts);
  if (!top.length) {
    return true;
  }
  const solutions = maybe(() => {
    const allowed = withoutShared(top, bottomsLeft);
    return solvePolynomial(joinParts(allowed, standIn).top, standIn, nothing, nothing);
  });
  if (!solutions) {
    return false;
  }
  return solutions.length > count || (solutions.length === 0 && count > 0);
}

/** The value with numbers in place of its letters. */
function withNumbers(value, numbers) {
  const putIn = (polynomial) => {
    let sum = zero;
    for (const { c, m } of p.terms(polynomial)) {
      let product = v.fromRational(c);
      for (const [atom, power] of m) {
        const number = numbers.get(atom) ?? v.fromAtom(atom);
        product = v.multiply(product, v.power(number, power, nothing));
      }
      sum = v.add(sum, product);
    }
    return sum;
  };
  return v.divide(putIn(value.top), putIn(value.bottom), nothing);
}

/** The letters in some values, each once. */
function lettersIn(values) {
  const letters = new Set();
  for (const { top, bottom } of values) {
    for (const atom of [...p.atoms(top), ...p.atoms(bottom)]) {
      if (p.isLetter(atom)) {
        letters.add(atom);
      }
    }
  }
  return [...letters];
}

/**
 * A polynomial with only the real solutions of this one, or null if that can't be found.
 * For the equation itself, `found` is how many solutions the answer gives. Those already have the
 * condition that the root in the quadratic formula is real. For a bottom it is null.
 * Each solution has to be there only once.
 */
function onlyReal(parts, letter, found) {
  let rest = parts;
  if (v.isZero(parts[0])) {
    rest = parts.slice(1);
  }
  const degree = rest.length - 1;
  if (degree <= 1) {
    return parts;
  }
  if (rest.some(v.hasLetters)) {
    if (degree === 2 && found === parts.length - 1) {
      return parts;
    }
    // In x(x^2+b^2) = 0 the part with x^2 has no real solution, which leaves x = 0.
    if (degree === 2 && rest !== parts && found === 1) {
      return [zero, one];
    }
    return null;
  }
  const solutions = maybe(() => solvePolynomial(joinParts(parts, letter).top, letter, nothing, nothing));
  if (!solutions) {
    return null;
  }
  if (solutions.length === parts.length - 1) {
    return parts;
  }
  let product = v.fromNumber(1);
  for (const solution of solutions) {
    if (!solution.value || solution.inside) {
      return null;
    }
    product = v.multiply(product, v.subtract(v.fromAtom(letter), solution.value));
  }
  return coefficientsOf(product.top, letter);
}

// ---- Factors without the letter being solved for ----

/**
 * Takes out the factor that all the coefficients share: kx+k is k times x+1.
 * With roots such as sqrt(2) next to letters it may miss some of it, but it never takes out too much.
 */
function withoutContent(parts) {
  const same = { content: one, parts };
  if (!parts.some(v.hasLetters)) {
    return same;
  }
  let content = zero;
  for (const part of parts) {
    content = commonFactor(content, part);
  }
  if (!v.hasLetters(content)) {
    return same;
  }
  const left = [];
  for (const part of parts) {
    const divided = v.divide(part, content, nothing);
    if (p.hasLetters(divided.bottom)) {
      return same;
    }
    left.push(divided);
  }
  return { content, parts: left };
}

/** A common factor of two polynomials: the greatest one, unless there are roots in them. */
function commonFactor(a, b) {
  if (v.isZero(a)) {
    return b;
  }
  if (v.isZero(b)) {
    return a;
  }
  // b/a in lowest terms has a without the common factor on the bottom.
  const without = v.fromPolynomial(v.divide(b, a, nothing).bottom);
  const factor = v.divide(a, without, nothing);
  if (p.hasLetters(factor.bottom)) {
    return one;
  }
  return factor;
}

/** Divides out everything that the value shares with another one. */
function withoutFactorsOf(value, other) {
  let shared = commonFactor(value, other);
  while (v.hasLetters(shared)) {
    value = v.divide(value, shared, nothing);
    shared = commonFactor(value, other);
  }
  return value;
}

/** a^2(a-1) has the same zeros as a(a-1), which is shorter. A repeated factor is also in every slope. */
function factorsOnce(value) {
  let repeated = v.fromPolynomial(value.top);
  for (const atom of p.atoms(value.top)) {
    if (p.isLetter(atom)) {
      repeated = commonFactor(repeated, slopeIn(value.top, atom));
    }
  }
  const once = v.divide(v.fromPolynomial(value.top), repeated, nothing);
  if (p.hasLetters(once.bottom)) {
    return value;
  }
  return once;
}

/** How fast a polynomial changes with one of its letters. */
function slopeIn(polynomial, letter) {
  let slope = new Map();
  for (const { c, m } of p.terms(polynomial)) {
    const power = p.powerOf(m, letter);
    const powers = m.filter(([atom]) => atom !== letter);
    powers.push([letter, q.add(power, q.rational(-1n))]);
    slope = p.add(slope, p.term(q.multiply(c, power), powers));
  }
  return v.fromPolynomial(slope);
}

/**
 * parts divided by a divisor that goes in evenly, without any factor that the division adds.
 * The divisor of (ax-1)(x-2) is x-1/a, with 1 in front, and dividing by that gives a(x-2).
 */
function quotientOf(parts, divisor) {
  const { quotient } = longDivision(parts, divisor);
  const whole = coefficientsOf(joinParts(quotient, standIn).top, standIn);
  const left = withoutContent(whole).parts;
  // Next to roots a factor can be missed. There is none if some coefficient is just a number.
  const isSure = !left.some(hasRoots) || left.some((part) => !v.isZero(part) && !v.hasLetters(part));
  if (left.some(v.hasLetters) && !isSure) {
    throw new Problem('unsupported', 'letters and roots in what is divided by');
  }
  return left;
}

const hasRoots = (value) => p.terms(value.top).some(({ m }) => m.some(([, power]) => power.d !== 1n));

/** Like coefficientsOf, but stops a power that is too high before making room for it. */
function denseParts(polynomial, letter) {
  q.spend(highestPower(polynomial, letter) * polynomial.size);
  return coefficientsOf(polynomial, letter);
}

/** a divided by b, both arrays of coefficients, lowest power first. An empty array is 0. */
function longDivision(a, b) {
  const left = [...a];
  const quotient = [];
  for (let shift = a.length - b.length; shift >= 0; shift--) {
    q.spend(b.length);
    const top = left[shift + b.length - 1];
    let times = zero;
    if (!v.isZero(top)) {
      times = v.divide(top, b.at(-1), nothing);
      for (let n = 0; n < b.length; n++) {
        left[shift + n] = v.subtract(left[shift + n], v.multiply(times, b[n]));
      }
    }
    quotient.unshift(times);
  }
  const remainder = left.slice(0, b.length - 1);
  while (remainder.length && v.isZero(remainder.at(-1))) {
    q.spend(1);
    remainder.pop();
  }
  return { quotient, remainder };
}

/** The greatest common divisor, with 1 in front of its highest power. Euclid's method. */
function sharedDivisor(a, b) {
  while (b.length) {
    [a, b] = [b, longDivision(a, b).remainder];
  }
  const divisor = [];
  for (const part of a) {
    divisor.push(v.divide(part, a.at(-1), nothing));
  }
  return divisor;
}

/** The same solutions, each only once: (x-1)^2(x+3) becomes (x-1)(x+3). A repeated factor is also in the slope. */
function eachOnce(parts) {
  const slope = [];
  for (let n = 1; n < parts.length; n++) {
    slope.push(v.multiply(v.fromNumber(n), parts[n]));
  }
  const repeated = sharedDivisor(parts, slope);
  if (repeated.length === 1) {
    return parts;
  }
  return quotientOf(parts, repeated);
}

/**
 * A value that is 0 exactly when a and b have a solution in common, while the numbers in front of
 * their highest powers aren't 0. It is worked out along the steps of Euclid's method, and only
 * whether it is 0 matters, so its sign is left alone.
 */
function resultant(a, b) {
  const highest = (value, power) => v.power(value, q.rational(BigInt(power)), nothing);
  if (b.length === 1) {
    return highest(b[0], a.length - 1);
  }
  const { remainder } = longDivision(a, b);
  if (!remainder.length) {
    return zero;
  }
  return v.multiply(highest(b.at(-1), a.length - remainder.length), resultant(b, remainder));
}

/** The polynomial with these coefficients. Its top has the same solutions. */
function joinParts(parts, letter) {
  let sum = zero;
  for (let n = parts.length - 1; n >= 0; n--) {
    sum = v.add(v.multiply(sum, v.fromAtom(letter)), parts[n]);
  }
  return sum;
}

function valueAt(parts, at) {
  let sum = zero;
  for (let n = parts.length - 1; n >= 0; n--) {
    sum = v.add(v.multiply(sum, at), parts[n]);
  }
  return sum;
}

/** The number that a decimal from fromFraction stands for, such as -1.5\cdot10^{20}. */
function readDecimal(latex) {
  const [, sign, whole, after = '', power = '0'] = latex.match(/^(-?)(\d+)(?:\.(\d+))?(?:\\cdot10\^\{(-?\d+)\})?$/);
  const shift = Number(power) - after.length;
  let n = BigInt(sign + whole + after);
  let d = 1n;
  if (shift > 0) {
    n *= 10n ** BigInt(shift);
  } else {
    d = 10n ** BigInt(-shift);
  }
  return v.fromRational(q.rational(n, d));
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
  } else {
    inside *= left;
  }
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
  const ranges = [];
  for (const solution of solutions) {
    if (solution.near) {
      ranges.push({ solution, ...solution.near });
      continue;
    }
    const size = maybe(() => closeTo(solution));
    if (!size) {
      return solutions;
    }
    ranges.push({ solution, low: size, high: size });
  }
  for (const range of ranges) {
    for (const other of ranges) {
      if (range !== other) {
        pullApart(range, other);
      }
    }
  }
  ranges.sort((a, b) => q.compare(a.high, b.high));
  const sorted = [];
  for (const { solution } of ranges) {
    sorted.push(solution);
  }
  return sorted;
}

/** Makes the ranges of two rounded solutions, or of a rounded and an exact one, smaller until they don't overlap. */
function pullApart(a, b) {
  while ((a.whole || b.whole) && q.compare(a.low, b.high) <= 0 && q.compare(b.low, a.high) <= 0) {
    for (const range of [a, b]) {
      if (range.whole) {
        Object.assign(range, narrow(range.whole, range));
      }
    }
  }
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
export function writeSolution({ value, inside, index, near, decimal: close }) {
  if (near) {
    return close.latex;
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

const fewestDigits = 10;
const mostDigits = 40;

/**
 * Gives every solution its decimal. They have ten digits, except where two solutions would look the
 * same. Those get more digits, one at a time, until they differ. If 40 digits aren't enough, exact
 * solutions get no decimal. A rounded solution is nothing but its decimal, so then there is no answer.
 */
function tellApart(solutions, isForbidden) {
  for (const solution of solutions) {
    solution.decimal = decimalOf(solution, fewestDigits);
  }
  let alike = lookingAlike(solutions, isForbidden);
  for (let digits = fewestDigits + 1; digits <= mostDigits && alike.length; digits++) {
    for (const solution of alike) {
      if (!solution.decimal.exact) {
        solution.decimal = decimalOf(solution, digits);
      }
    }
    alike = lookingAlike(solutions, isForbidden);
  }
  for (const solution of alike) {
    if (solution.near) {
      throw new Problem('too-big', 'solutions too close together to write apart');
    }
    solution.decimal = null;
  }
}

/** The solutions whose decimal is also the decimal of another one, or of a forbidden value. */
function lookingAlike(solutions, isForbidden) {
  const alike = [];
  for (const solution of solutions) {
    // An exact decimal is the solution itself, so only a rounded one can land on a forbidden value.
    if (solution.decimal && !solution.decimal.exact && isForbidden(solution.decimal.latex)) {
      alike.push(solution);
      continue;
    }
    for (const other of solutions) {
      if (solution !== other && solution.decimal && other.decimal && solution.decimal.latex === other.decimal.latex) {
        alike.push(solution);
        break;
      }
    }
  }
  return alike;
}

/** A solution rounded to this many digits, or null if it has letters or can't be worked out. */
function decimalOf(solution, digits) {
  if (solution.near) {
    // When both ends round to the same digits, so does the solution between them.
    while (fromFraction(solution.near.low, digits).latex !== fromFraction(solution.near.high, digits).latex) {
      solution.near = { whole: solution.near.whole, ...narrow(solution.near.whole, solution.near) };
    }
    return { latex: fromFraction(solution.near.high, digits).latex, exact: false };
  }
  if (!solution.inside) {
    return maybe(() => decimal(solution.value, digits));
  }
  const close = maybe(() => closeTo(solution));
  if (!close) {
    return null;
  }
  return { ...fromFraction(close, digits), exact: false };
}

const sizeOf = ({ n, d }) => ({ n: q.abs(n), d });

// Enough for the 40 digits that a decimal can have, with some to spare.
const rightDigits = 50n;

/** A fraction that has about 50 right digits of a solution. Null if it has letters. */
function closeTo({ value, inside, index }) {
  if (!inside) {
    if (v.hasLetters(value)) {
      return null;
    }
    return closeToValue(value, rightDigits);
  }
  if (v.hasLetters(inside)) {
    return null;
  }
  const parts = splitAtStandIn(value.top);
  const bottom = v.fromPolynomial(value.bottom);
  const before = v.divide(v.fromPolynomial(parts.before), bottom, nothing);
  const times = v.divide(v.fromPolynomial(parts.times), bottom, nothing);
  // The root can be just a number while the rest isn't, as in (1+sqrt(1+sqrt(2)))/b.
  if (v.hasLetters(before) || v.hasLetters(times)) {
    return null;
  }
  if (index === 2 && signOf(before) * signOf(times) < 0) {
    // 10 - sqrt(99) loses digits, because the two nearly cancel. It is also
    // (10^2 - 99) / (10 + sqrt(99)), where the top is exact and nothing cancels below.
    const top = v.subtract(v.multiply(before, before), v.multiply(v.multiply(times, times), inside));
    const a = closeToValue(before, rightDigits);
    const b = q.multiply(closeToValue(times, rightDigits), closeToRoot(inside, index, rightDigits));
    return q.divide(closeToValue(top, rightDigits), q.add(a, q.negate(b)));
  }
  // Higher roots have no such trick, so work with more digits until enough are left.
  for (let digits = rightDigits; digits <= 1600n; digits *= 2n) {
    const a = closeToValue(before, digits);
    const b = q.multiply(closeToValue(times, digits), closeToRoot(inside, index, digits));
    const sum = q.add(a, b);
    let largest = sizeOf(a);
    if (q.compare(sizeOf(b), largest) > 0) {
      largest = sizeOf(b);
    }
    const lost = q.multiply(largest, q.rational(1n, 10n ** (digits - rightDigits + 5n)));
    if (q.compare(sizeOf(sum), lost) > 0) {
      return sum;
    }
  }
  return null;
}

/** A fraction with this many right digits of the root of a value above 0. */
function closeToRoot(value, index, digits) {
  const { n, d } = closeToValue(value, digits);
  const enough = 10n ** digits;
  for (let places = digits; ; places *= 2n) {
    const root = q.wholeRoot((n * 10n ** (places * BigInt(index))) / d, index);
    if (root >= enough) {
      return q.rational(root, 10n ** places);
    }
  }
}

/** A fraction with this many right digits of a value without letters. */
function closeToValue(value, digits) {
  const exact = v.asRational(value);
  if (exact) {
    return exact;
  }
  const top = approximate(value.top, digits);
  const bottom = approximate(value.bottom, digits);
  return q.rational(top.value * 10n ** BigInt(bottom.digits), bottom.value * 10n ** BigInt(top.digits));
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
 * The one real solution of a cubic, when Cardano's formula gives something short enough to use.
 * Null when it doesn't, or when there are three real solutions.
 *
 * Shift x so that the cubic is t^3 + bt + c = 0. Then look for t as a sum, t = u + w:
 *   1. (u+w)^3 = u^3 + w^3 + 3uw(u+w), which is t^3 = 3uw t + (u^3 + w^3).
 *   2. The cubic says t^3 = -bt - c. They match if uw = -b/3 and u^3 + w^3 = -c.
 *   3. So the sum of u^3 and w^3 is known, and their product (-b/3)^3 is too. A quadratic
 *      finds them: they are -c/2 plus and minus sqrt((c/2)^2 + (b/3)^3).
 *
 * Example: t^3 - 6t - 6 = 0 has -c/2 = 3 and b/3 = -2. The root is sqrt(9-8) = 1, so u^3 = 4
 * and w^3 = 2, and t = cbrt(4) + cbrt(2). If that root isn't a fraction, there would be roots
 * inside roots, and a decimal is more use.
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

/** Every real solution as a range that has only that one in it. */
function nearSolutions(whole) {
  const solutions = [];
  for (const { low, high } of separate(whole)) {
    solutions.push({ near: { whole, low, high } });
  }
  return solutions;
}
