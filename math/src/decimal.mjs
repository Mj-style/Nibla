// Decimals, worked out from an exact value to as many digits as needed.
import * as p from './polynomial.mjs';
import * as q from './rational.mjs';
import { Problem } from './problem.mjs';

// The first 100 decimals, from OEIS A000796 and A001113.
const constants = {
  '\\pi': 31415926535897932384626433832795028841971693993751058209749445923078164062862089986280348253421170679n,
  e: 27182818284590452353602874713526624977572470936999595749669676277240766303535475945713821785251664274n,
};
const constantDigits = 100;

/** p times 10^digits, and the most it could be off by. */
function scaled(polynomial, digits) {
  const unit = 10n ** BigInt(digits);
  const over = 10n ** BigInt(constantDigits);
  let sum = 0n;
  let error = 0n;
  for (const { c, m } of p.terms(polynomial)) {
    let product = unit;
    let lost = 0n; // how often pi and e were used, each good to one part in `over`
    for (const [atom, { n, d }] of m) {
      let inside;
      if (atom in constants) {
        if (n > 2000n) throw new Problem('too-big', 'too big to work out');
        inside = (constants[atom] ** n * unit ** d) / over ** n;
        lost += n;
      } else inside = BigInt(atom) ** n * unit ** d;
      product = (product * q.wholeRoot(inside, Number(d))) / unit;
    }
    const size = q.abs(product * c.n) / c.d;
    sum += (product * c.n) / c.d;
    // Every atom is above 1, so each rounding costs at most one part in `unit`.
    error += (size * BigInt(2 * m.length)) / unit + (size * lost) / over + q.abs(c.n) / c.d + 3n;
  }
  return { sum, error };
}

/** p times 10^digits, with digits high enough that at least `right` of them are right. */
export function approximate(polynomial, right = 20n) {
  const usesConstants = p.terms(polynomial).some(({ m }) => m.some(([atom]) => atom in constants));
  for (let digits = 50; digits <= (usesConstants ? 100 : 6400); digits *= 2) {
    const { sum, error } = scaled(polynomial, digits);
    if (q.abs(sum) > error * 10n ** right) return { value: sum, digits };
  }
  throw new Problem('too-big', 'too close to zero to tell');
}

/** -1, 0 or 1. Zero is decided exactly, never by rounding. */
export function signOf({ top, bottom }) {
  if (p.isZero(top)) return 0;
  const sign = (polynomial) => {
    const exact = p.asRational(polynomial);
    return (exact ? exact.n : approximate(polynomial).value) < 0n ? -1 : 1;
  };
  return sign(top) * sign(bottom);
}

const shown = 10;

/** A value as a decimal, or null if it has letters. `exact` is false when it had to be rounded, to `most` digits. */
export function decimal(v, most = shown) {
  if (p.hasLetters(v.top) || p.hasLetters(v.bottom)) return null;
  const [top, bottom] = [p.asRational(v.top), p.asRational(v.bottom)];
  if (top && bottom) return fromFraction(q.divide(top, bottom), most);
  const right = BigInt(most + 10);
  const [a, b] = [approximate(v.top, right), approximate(v.bottom, right)];
  const value = q.rational(a.value * 10n ** BigInt(b.digits), b.value * 10n ** BigInt(a.digits));
  return { ...fromFraction(value, most), exact: false };
}

/** A fraction as a decimal, rounded to ten digits, or to `most`. */
export function fromFraction({ n, d }, most = shown) {
  const sign = n < 0n ? '-' : '';
  n = q.abs(n);
  if (d === 1n) return { latex: `${sign}${n}`, exact: true };
  // A fraction ends as a decimal when its bottom is made only of 2s and 5s.
  let places = 0;
  for (let rest = d; places <= 12; places++) {
    if (10n ** BigInt(places) % rest === 0n) return { latex: sign + place(String((n * 10n ** BigInt(places)) / d), places), exact: true };
  }
  // Otherwise keep the first `most` digits. `size` is how many digits sit before the point.
  let size = String(n / d).length;
  if (n < d) for (size = 0; n * 10n ** BigInt(1 - size) < d; size--);
  let cut = most - size;
  const up = 10n ** BigInt(Math.max(cut, 0));
  const down = 10n ** BigInt(Math.max(-cut, 0));
  let digits = String((2n * n * up + d * down) / (2n * d * down));
  if (digits.length > most) [digits, size, cut] = [digits.slice(0, -1), size + 1, cut - 1];
  if (size > 12 || size < -5) {
    const tail = digits.slice(1).replace(/0+$/, '');
    return { latex: `${sign}${digits[0]}${tail && `.${tail}`}\\cdot10^{${size - 1}}`, exact: false };
  }
  if (cut <= 0) return { latex: `${sign}${digits}${'0'.repeat(-cut)}`, exact: false };
  return { latex: sign + place(digits, cut).replace(/\.?0+$/, ''), exact: false };
}

function place(digits, places) {
  if (!places) return digits;
  const padded = digits.padStart(places + 1, '0');
  return `${padded.slice(0, -places)}.${padded.slice(-places)}`;
}
