// Exact fractions. n and d are whole numbers of any size, in lowest terms, with d above 0.
import { Problem } from './problem.mjs';

export const abs = (n) => (n < 0n ? -n : n);
export function gcd(a, b) {
  [a, b] = [abs(a), abs(b)];
  while (b) [a, b] = [b, a % b];
  return a;
}
export const lcm = (a, b) => (a / gcd(a, b)) * b;
/** Roughly how many bits a whole number takes, never less than it really does. */
export const bits = (n) => abs(n).toString(16).length * 4;

// Steps left before giving up, so that a huge problem can't freeze the app. A step
// takes a few millionths of a second, and work on long numbers counts as many steps.
let left = 0;
export const allow = (steps) => (left = steps);
export const stepsLeft = () => left;
export function spend(steps) {
  left -= steps;
  if (left < 0) throw new Problem('too-big', 'too much work');
}
const small = 1n << 256n;
const mostBits = 100000;

export function rational(n, d = 1n) {
  if (d === 0n) throw new Problem('undefined', 'division by zero');
  if (d === 1n && n < small && n > -small) return { n, d };
  if (n > small || n < -small || d > small || d < -small) {
    const size = Math.max(bits(n), bits(d));
    if (size > mostBits) throw new Problem('too-big', 'too big to write out');
    // Finding a common divisor takes time that grows with the square of the length.
    spend((size / 200) ** 2);
  }
  const g = gcd(n, d) * (d < 0n ? -1n : 1n);
  return { n: n / g, d: d / g };
}
export const zero = rational(0n);
export const one = rational(1n);
export const add = (a, b) => rational(a.n * b.d + b.n * a.d, a.d * b.d);
export const multiply = (a, b) => rational(a.n * b.n, a.d * b.d);
export const divide = (a, b) => rational(a.n * b.d, a.d * b.n);
export const negate = (a) => ({ n: -a.n, d: a.d });
export const compare = (a, b) => {
  const difference = a.n * b.d - b.n * a.d;
  return difference < 0n ? -1 : difference > 0n ? 1 : 0;
};

/** The largest whole number whose power `index` is at most n, for n of 0 or more. */
export function wholeRoot(n, index) {
  if (n < 2n) return n;
  const k = BigInt(index);
  spend((bits(n) / 200) ** 2);
  // Newton's method, starting above the answer and stepping down to it.
  let guess = 1n << BigInt(Math.ceil(bits(n) / index));
  for (;;) {
    const next = ((k - 1n) * guess + n / guess ** (k - 1n)) / k;
    if (next >= guess) return guess;
    guess = next;
  }
}

/** The primes that make up n, as [prime, how many]. */
export function factor(n) {
  const found = [];
  const take = (p) => {
    let count = 0n;
    while (n % p === 0n) [n, count] = [n / p, count + 1n];
    if (count) found.push([p, count]);
  };
  take(2n);
  for (let p = 3n; p < 100000n && p * p <= n; p += 2n) take(p);
  // Anything left with no divisor below 100000 is prime, unless it is at least 100000 squared.
  if (n >= 10000000000n) throw new Problem('too-big', 'too big to take apart');
  if (n > 1n) found.push([n, 1n]);
  return found;
}
