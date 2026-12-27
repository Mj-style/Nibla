// Exact values: a polynomial over a polynomial.
import * as p from './polynomial.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';
import { signOf } from './decimal.mjs';

const make = (top, bottom) => p.reduce(top, bottom);
const whole = (top) => ({ top, bottom: p.number(1) });

export const fromRational = (r) => whole(p.term(r));
export const fromNumber = (n) => whole(p.number(n));
export const fromAtom = (atom) => whole(p.term(q.one, [[atom, q.one]]));
export const fromPolynomial = whole;

export const isZero = (v) => p.isZero(v.top);
export const hasLetters = (v) => p.hasLetters(v.top) || p.hasLetters(v.bottom);
/** Whether a and b are the same wherever both have a value. Never a guess. */
export const equal = (a, b) => isZero(subtract(a, b));
/** The fraction v is equal to, or null if it has roots, pi, e or letters. */
export const asRational = (v) => (p.asRational(v.bottom) && p.asRational(v.top) ? q.divide(p.asRational(v.top), p.asRational(v.bottom)) : null);

export const negate = (v) => ({ top: p.negate(v.top), bottom: v.bottom });
export const add = (a, b) => make(p.add(p.multiply(a.top, b.bottom), p.multiply(b.top, a.bottom)), p.multiply(a.bottom, b.bottom));
export const subtract = (a, b) => add(a, negate(b));
export const multiply = (a, b) => make(p.multiply(a.top, b.top), p.multiply(a.bottom, b.bottom));
/** a / b. If b has letters, the answer only holds where b isn't zero, so `assume` is told about b. */
export function divide(a, b, assume) {
  if (hasLetters(b)) assume(b);
  return make(p.multiply(a.top, b.bottom), p.multiply(a.bottom, b.top));
}

const mostBits = 40000;
const coefficientBits = (v) => Math.max(...[...p.terms(v.top), ...p.terms(v.bottom)].map(({ c }) => Math.max(q.bits(c.n), q.bits(c.d))));

export function power(base, exponent, assume) {
  if (exponent.d !== 1n) return rootPower(base, exponent);
  if (exponent.n <= 0n) {
    if (isZero(base)) throw new Problem('undefined', 'zero to a power of zero or less');
    if (hasLetters(base)) assume(base);
    if (exponent.n === 0n) return fromNumber(1);
    return power(make(base.bottom, base.top), q.negate(exponent), assume);
  }
  const plain = asRational(base);
  if (plain && plain.d === 1n && q.abs(plain.n) < 2n) return exponent.n % 2n === 0n ? fromRational(q.multiply(plain, plain)) : base;
  const cost = BigInt(coefficientBits(base)) * exponent.n;
  const many = base.top.size > 1 || base.bottom.size > 1;
  if (cost > mostBits || (many && exponent.n > 100n)) throw new Problem('too-big', 'too big to write out');
  let result = fromNumber(1);
  for (let left = exponent.n, square = base; left; left >>= 1n) {
    if (left & 1n) result = multiply(result, square);
    if (left > 1n) square = multiply(square, square);
  }
  return result;
}

/** base to a fraction such as 1/2. Real answers only: the cube root of -8 is -2. */
function rootPower(base, exponent) {
  if (hasLetters(base)) throw new Problem('unsupported', 'a root of letters');
  if (exponent.d > 100n || q.abs(exponent.n) > 1000n) throw new Problem('too-big', 'root too large');
  if (isZero(base)) {
    if (exponent.n < 0n) throw new Problem('undefined', 'division by zero');
    return base;
  }
  let sign = 1;
  if (signOf(base) < 0) {
    if (exponent.d % 2n === 0n) throw new Problem('not-real', 'an even root of a negative number');
    if (exponent.n % 2n !== 0n) sign = -1;
  }
  if (base.top.size > 1 || base.bottom.size > 1) throw new Problem('unsupported', 'a root of a sum of roots');
  const [{ c, m }] = p.terms(base.top);
  const [{ c: bottomC, m: bottomM }] = p.terms(base.bottom);
  const size = q.divide(c, bottomC);
  const raise = (powers, direction) => powers.map(([atom, power]) => [atom, q.multiply(q.multiply(power, exponent), q.rational(direction))]);
  const primes = (n, direction) => raise(wholePowers(n, exponent.d), direction);
  let result = fromNumber(sign);
  for (const [atom, power] of [...primes(q.abs(size.n), 1n), ...primes(size.d, -1n), ...raise(m, 1n), ...raise(bottomM, -1n)]) {
    if (q.abs(power.n) * BigInt(/^\d/.test(atom) ? q.bits(BigInt(atom)) : 1) > mostBits) throw new Problem('too-big', 'too big to write out');
    const isPrime = /^\d/.test(atom);
    const factor = p.term(q.one, [[atom, isPrime || power.n > 0n ? power : q.negate(power)]]);
    result = multiply(result, isPrime || power.n > 0n ? whole(factor) : make(p.number(1), factor));
  }
  return result;
}

/** n as powers of smaller numbers. Tries an exact root first, so that a huge square needs no factoring. */
function wholePowers(n, index) {
  const root = q.wholeRoot(n, Number(index));
  if (root ** index === n) return [[String(root), q.rational(index)]];
  return q.factor(n).map(([prime, count]) => [String(prime), q.rational(count)]);
}

export function absolute(v) {
  if (hasLetters(v)) throw new Problem('unsupported', 'the absolute value of letters');
  return signOf(v) < 0 ? negate(v) : v;
}

export function factorial(v) {
  const n = asRational(v);
  if (!n) throw new Problem('unsupported', 'a factorial of something other than a number');
  if (n.d !== 1n || n.n < 0n) throw new Problem('undefined', 'a factorial needs a whole number of 0 or more');
  if (n.n > 1000n) throw new Problem('too-big', 'too big to write out');
  let result = 1n;
  for (let i = 2n; i <= n.n; i++) result *= i;
  return fromRational(q.rational(result));
}
