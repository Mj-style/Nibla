// Sums of products, such as 3x^2 - 1/2 xy + 2 sqrt(3) pi.
//
// A polynomial is a Map from a product's key to { c, m }: a fraction c, and a
// product m of atoms raised to powers. An atom is a letter, pi, e, or a prime
// number. sqrt(12) is stored as 2 times the prime 3 to the power 1/2.
//
// Powers of primes always stay at least 0 and below 1. Different products of
// such roots can never cancel out (a theorem by Besicovitch, 1940), so a number
// built from roots is zero exactly when its Map is empty. That is what lets the
// engine be certain where decimals could only guess. (It treats pi and e as
// unrelated. Nobody has proved that, but nobody has found a link either.)
import * as q from './rational.mjs';
import { spend } from './rational.mjs';
import { Problem } from './problem.mjs';

// The 100th root is the highest that decimals can be worked out for quickly.
const mostIndex = 100n;
const isPrime = (atom) => /^\d/.test(atom);
export const isLetter = (atom) => !isPrime(atom) && atom !== '\\pi' && atom !== 'e';

const rank = (atom) => (isPrime(atom) ? 0 : isLetter(atom) ? 2 : 1);
const atomOrder = (a, b) => rank(a) - rank(b) || (isPrime(a) ? Number(BigInt(a) - BigInt(b)) : a < b ? -1 : a > b ? 1 : 0);

/** Adds the term c times the atoms in `powers` (pairs of atom and fraction) to p. */
function addTerm(p, c, powers) {
  const m = [];
  for (let [atom, power] of powers) {
    if (power.d > mostIndex) throw new Problem('too-big', 'too high a root');
    if (isPrime(atom)) {
      // 2^(5/2) becomes 4 times 2^(1/2), and 2^(-1/2) becomes 1/2 times 2^(1/2).
      const whole = (power.n - (((power.n % power.d) + power.d) % power.d)) / power.d;
      const base = BigInt(atom);
      c = whole < 0n ? q.divide(c, q.rational(base ** -whole)) : q.multiply(c, q.rational(base ** whole));
      power = q.add(power, q.rational(-whole));
    }
    if (power.n !== 0n) m.push([atom, power]);
  }
  m.sort(([a], [b]) => atomOrder(a, b));
  const key = m.map(([atom, { n, d }]) => `${atom}^${n}/${d}`).join(' ');
  const sum = p.has(key) ? q.add(p.get(key).c, c) : c;
  if (sum.n === 0n) p.delete(key);
  else p.set(key, { c: sum, m });
  return p;
}

export const term = (c, powers = []) => (c.n === 0n ? new Map() : addTerm(new Map(), c, powers));
export const number = (n) => term(q.rational(BigInt(n)));
export const terms = (p) => [...p.values()];
export const isZero = (p) => p.size === 0;
export const atoms = (p) => new Set(terms(p).flatMap(({ m }) => m.map(([atom]) => atom)));
export const hasLetters = (p) => [...atoms(p)].some(isLetter);
/** The fraction p is equal to, or null if it has any atoms. */
export const asRational = (p) => (isZero(p) ? q.zero : p.size === 1 && p.has('') ? p.get('').c : null);
export const powerOf = (m, atom) => m.find(([a]) => a === atom)?.[1] ?? q.zero;

export function add(a, b) {
  spend(a.size + b.size);
  const sum = new Map(a);
  for (const { c, m } of terms(b)) addTerm(sum, c, m);
  return sum;
}
export const scale = (p, c) => (c.n === 0n ? new Map() : new Map([...p].map(([key, t]) => [key, { c: q.multiply(t.c, c), m: t.m }])));
export const negate = (p) => scale(p, q.rational(-1n));
export const subtract = (a, b) => add(a, negate(b));

const joined = (a, b, sign = 1n) => {
  const powers = new Map(a);
  for (const [atom, power] of b) powers.set(atom, q.add(powers.get(atom) ?? q.zero, { n: sign * power.n, d: power.d }));
  return [...powers];
};
export function multiply(a, b) {
  spend(a.size * b.size);
  const product = new Map();
  for (const s of terms(a)) for (const t of terms(b)) addTerm(product, q.multiply(s.c, t.c), joined(s.m, t.m));
  return product;
}

/** p with only the terms where the atom has this power, and that atom taken out. */
function coefficient(p, atom, power) {
  const found = new Map();
  for (const { c, m } of terms(p)) {
    if (q.compare(powerOf(m, atom), power) === 0) addTerm(found, c, m.filter(([a]) => a !== atom));
  }
  return found;
}

/** Splits p by the roots in it: 3x + sqrt(2)y gives [3x, y] and [none, sqrt(2)]. */
function byRoot(p) {
  const groups = new Map();
  for (const { c, m } of terms(p)) {
    const root = m.filter(([atom]) => isPrime(atom));
    const key = JSON.stringify(root.map(([atom, { n, d }]) => [atom, `${n}/${d}`]));
    if (!groups.has(key)) groups.set(key, new Map());
    addTerm(groups.get(key), c, m.filter(([atom]) => !isPrime(atom)));
  }
  return [...groups.values()];
}

/** The biggest fraction that goes evenly into every coefficient, with the first term's sign. */
export function content(p) {
  const all = ordered(p);
  if (!all.length) return q.one;
  const n = all.reduce((g, { c }) => q.gcd(g, c.n), 0n);
  const d = all.reduce((l, { c }) => q.lcm(l, c.d), 1n);
  return q.rational(all[0].c.n < 0n ? -n : n, d);
}
export const primitive = (p) => scale(p, q.divide(q.one, content(p)));

/** Terms in reading order: highest power first, then alphabetical, then plain numbers before roots. */
export function ordered(p) {
  const letters = (m) => m.filter(([atom]) => isLetter(atom));
  const degree = (m) => letters(m).reduce((sum, [, power]) => q.add(sum, power), q.zero);
  const names = [...atoms(p)].filter(isLetter).sort();
  const compare = (a, b) => {
    const byDegree = q.compare(degree(b.m), degree(a.m));
    if (byDegree) return byDegree;
    for (const name of names) {
      const byName = q.compare(powerOf(b.m, name), powerOf(a.m, name));
      if (byName) return byName;
    }
    const [x, y] = [a, b].map(({ m }) => m.filter(([atom]) => !isLetter(atom)));
    for (let i = 0; i < Math.max(x.length, y.length); i++) {
      if (!x[i] || !y[i]) return x[i] ? 1 : -1;
      const byAtom = atomOrder(x[i][0], y[i][0]) || q.compare(x[i][1], y[i][1]);
      if (byAtom) return byAtom;
    }
    return 0;
  };
  return terms(p).sort(compare);
}

// ---- Common factors, so that (k-1)/(k^2-1) becomes 1/(k+1) ----

const degreeIn = (p, atom) => terms(p).reduce((most, { m }) => (q.compare(powerOf(m, atom), most) > 0 ? powerOf(m, atom) : most), q.zero);
const isConstant = (p) => atoms(p).size === 0;

/** a divided by b, when b is known to go in evenly. */
function exactDivide(a, b) {
  const names = [...atoms(b)].sort(atomOrder);
  const leading = (p) =>
    terms(p).reduce((best, t) => {
      for (const name of names) {
        const order = q.compare(powerOf(t.m, name), powerOf(best.m, name));
        if (order) return order > 0 ? t : best;
      }
      return best;
    });
  // Terms that tie on b's atoms differ in other atoms, and those never affect the division.
  const first = leading(b);
  let quotient = new Map();
  while (!isZero(a)) {
    const next = leading(a);
    const step = term(q.divide(next.c, first.c), joined(next.m, first.m, -1n));
    quotient = add(quotient, step);
    a = subtract(a, multiply(step, b));
  }
  return quotient;
}

function contentIn(p, atom) {
  const powers = new Map(terms(p).map(({ m }) => [String(powerOf(m, atom).n), powerOf(m, atom)]));
  return [...powers.values()].map((power) => coefficient(p, atom, power)).reduce(commonFactor);
}

/** The greatest common divisor of two polynomials with whole powers and no roots. */
function commonFactor(a, b) {
  if (isZero(a)) return primitive(b);
  if (isZero(b)) return primitive(a);
  if (isConstant(a) || isConstant(b)) return number(1);
  const [atom] = atoms(a);
  if (!atoms(b).has(atom)) return commonFactor(contentIn(a, atom), b);
  const [outerA, outerB] = [contentIn(a, atom), contentIn(b, atom)];
  let [high, low] = [exactDivide(a, outerA), exactDivide(b, outerB)];
  if (q.compare(degreeIn(high, atom), degreeIn(low, atom)) < 0) [high, low] = [low, high];
  // Euclid's method: keep replacing the pair with the smaller one and the remainder.
  while (!isZero(low)) {
    const degree = degreeIn(low, atom);
    if (degree.n === 0n) return primitive(commonFactor(outerA, outerB));
    const lead = coefficient(low, atom, degree);
    let rest = high;
    while (!isZero(rest) && q.compare(degreeIn(rest, atom), degree) >= 0) {
      const top = degreeIn(rest, atom);
      const shift = term(q.one, [[atom, q.add(top, q.negate(degree))]]);
      rest = subtract(multiply(rest, lead), multiply(multiply(low, coefficient(rest, atom, top)), shift));
    }
    [high, low] = [low, isZero(rest) ? rest : primitive(exactDivide(rest, contentIn(rest, atom)))];
  }
  return primitive(multiply(high, commonFactor(outerA, outerB)));
}

// ---- Fractions of polynomials ----

/** Removes roots from the bottom of a fraction where multiplying by a partner can do it. */
function clearRoots(top, bottom) {
  if (bottom.size === 1) {
    const [{ m }] = terms(bottom);
    const partner = term(q.one, m.filter(([atom]) => isPrime(atom)).map(([atom, power]) => [atom, q.negate(power)]));
    return [multiply(top, partner), multiply(bottom, partner)];
  }
  // Cube roots and higher have no simple partner, so leave the whole bottom alone.
  if (terms(bottom).some(({ m }) => m.some(([atom, power]) => isPrime(atom) && power.d > 2n))) return [top, bottom];
  for (;;) {
    const root = [...atoms(bottom)].find(isPrime);
    if (!root) return [top, bottom];
    // 1 + sqrt(2) has the partner 1 - sqrt(2), and their product has no sqrt(2).
    const partner = new Map([...bottom].map(([key, { c, m }]) => [key, { c: powerOf(m, root).n ? q.negate(c) : c, m }]));
    [top, bottom] = [multiply(top, partner), multiply(bottom, partner)];
  }
}

/** The fraction that a is of b, or null if it isn't a plain fraction of it. */
function ratio(a, b) {
  const [key] = b.keys();
  if (a.size !== b.size || !a.has(key)) return null;
  const times = q.divide(a.get(key).c, b.get(key).c);
  return isZero(subtract(a, scale(b, times))) ? times : null;
}

/**
 * top / bottom, simplified. bottom has whole coefficients and a positive first term.
 * Roots stay on the bottom when it also has letters or higher roots, as in
 * 1/(x + sqrt(2)): multiplying by x - sqrt(2) would break it where x is sqrt(2).
 * Such a fraction may not be in lowest terms, but it is zero only when top is.
 */
export function reduce(top, bottom) {
  if (isZero(bottom)) throw new Problem('undefined', 'division by zero');
  if (isZero(top)) return { top, bottom: number(1) };
  const shared = [...atoms(bottom)].filter((atom) => !isPrime(atom));
  const lowest = shared.map((atom) => {
    const powers = [...terms(top), ...terms(bottom)].map(({ m }) => powerOf(m, atom));
    return [atom, q.negate(powers.reduce((a, b) => (q.compare(a, b) < 0 ? a : b)))];
  });
  const shift = term(q.one, lowest);
  [top, bottom] = [multiply(top, shift), multiply(bottom, shift)];

  if (bottom.size === 1 || !hasLetters(bottom)) [top, bottom] = clearRoots(top, bottom);
  const times = ratio(top, bottom);
  if (times) return { top: term(times), bottom: number(1) };

  const everyTerm = [...terms(top), ...terms(bottom)];
  const plain = everyTerm.every(({ m }) => m.every(([atom, power]) => isPrime(atom) || power.d === 1n));
  if (plain && !isConstant(bottom) && ![...atoms(bottom)].some(isPrime)) {
    const factor = byRoot(top).reduce(commonFactor, bottom);
    if (!isConstant(factor)) [top, bottom] = [exactDivide(top, factor), exactDivide(bottom, factor)];
  }
  const size = q.divide(q.one, content(bottom));
  return { top: scale(top, size), bottom: scale(bottom, size) };
}
