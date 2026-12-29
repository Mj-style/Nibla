// Polynomials with whole numbers as coefficients: dividing them, counting and closing in on their
// real solutions, and finding factors. roots.mjs decides which of these an equation needs.
//
// A polynomial is an array of its coefficients, lowest power first: x^2-5x+6 is [6n, -5n, 1n].
import * as q from './rational.mjs';

/** Divides whole numbers by the biggest number that goes into all of them. */
export function withoutCommon(whole) {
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

/** a / b for whole coefficients, or null if b doesn't go in evenly. */
export function divideWhole(a, b) {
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
export function withoutRepeatedFactors(whole) {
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

// ---- Counting and closing in on solutions ----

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
 * Finds a range for each real solution, with exactly one solution in each. A range leaves out
 * its low end but not its high end. No solution may be there twice.
 *
 * Sturm's theorem (1829) counts the solutions between two numbers, so none can be missed:
 *   1. Make a chain. Start with the polynomial and its slope. Each next one is the remainder of
 *      dividing the last two, with its signs flipped.
 *   2. Put a number into the whole chain, and count how often the sign changes from + to - or back.
 *   3. The count at the low number, minus the count at the high one, is how many solutions
 *      are between them.
 *
 * Example: x^2-2 has the slope 2x. Dividing them leaves -2, which flips to 2. The chain is x^2-2, 2x, 2.
 *   x=-2 gives  2, -4, 2: two changes.
 *   x=0  gives -2,  0, 2: one change (a 0 is skipped).
 *   x=2  gives  2,  4, 2: no changes.
 * So one solution is between -2 and 0, and one between 0 and 2. They are -sqrt(2) and sqrt(2).
 */
export function separate(whole) {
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
export function narrow(whole, { low, high }) {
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
export function fractionAt(whole, place) {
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

// ---- Splitting into factors ----

const mostToSplit = 10;

/**
 * A factor with whole coefficients, or null if none is found. Ordinary decimals suggest it: they give
 * every solution, complex ones too, and a factor is a few of the solutions multiplied together.
 * Exact division then decides, so a bad guess can't cause a wrong answer.
 */
export function findFactor(whole) {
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
