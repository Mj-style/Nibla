// Finds approximations written with an equals sign, such as \frac{1}{1-x}, then =1+x+x^2.
//
// The test is how fast the gap between the two sides shrinks. Near x=0, the gap in this example is
// about x^3, which is smaller than x^2, the last term that was kept. A wrong x^2 term would leave a
// gap of about x^2. So the gap must shrink faster than the last term does.
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { Problem } from '../problem.mjs';
import { lettersIn } from '../read.mjs';
import { isEquation, lastSide, nodes, sidesOf, withoutBrackets } from './line.mjs';
import { coefficients, degree, lettersOf, toNumber, valueOf } from './numbers.mjs';
import { orderOf, solutions } from './points.mjs';

/** Whether the new line keeps only the first terms of what was there. */
export function isApproximation({ from, to }) {
  const [before] = from;
  if (from.length > 1 || to.relations.length > 1) return false;
  if (!to.continued && !(before.name && before.name === to.name)) {
    return isRootApproximation(before, to) || isApproximationInside(before, to);
  }
  const sides = to.relations[0].sides.slice(1);
  let previous = lastSide(before);
  let found = false;
  // In =1+x+x^2=5, the first side is an approximation, but the 5 is still wrong.
  return (
    sides.every((side) => {
      const values = [previous, side].map((tree) => valueOf(tree));
      const same = !values.includes(null) && v.equal(...values);
      const near = !same && (keepsFirstTerms(lastSide(before), side) || keepsFirstTerms(side, lastSide(before)) || isNearNumber(...values));
      found ||= near;
      previous = side;
      return same || near;
    }) && found
  );
}

/**
 * \frac{1}{(1-x)^2}=1.02, then 1+2x=1.02, approximates one side. \frac{F}{m}=\frac{k}{(1-x)^2}, then F=mk(1+2x),
 * also solves for a letter.
 */
function isApproximationInside(before, to) {
  if (before.relations.length > 1 || !isEquation(before) || !isEquation(to)) {
    return false;
  }
  const [old, now] = [before, to].map((line) => line.relations[0].sides);
  if (old.length !== 2 || now.length !== 2) {
    return false;
  }
  for (const i of [0, 1]) {
    const [kept, same] = [valueOf(old[1 - i]), valueOf(now[1 - i])];
    if (kept && same && v.equal(kept, same)) {
      return keepsFirstTerms(old[i], now[i]);
    }
  }
  const [name, after] = now;
  if (name.type !== 'letter' || lettersIn(after).has(name.name)) {
    return false;
  }
  const letters = orderOf([before]).filter((letter) => letter !== name.name);
  const height = (known) => rootNear(before, name.name, letters, known, valueOf(after, known));
  return letters.some((letter) => {
    if (!lettersIn(after).has(letter)) {
      return false;
    }
    // A plain sum of powers has nothing to approximate, unless it is a long power such as (1+x)^5.
    const sides = old.filter((side) => lettersIn(side).has(letter));
    const mayShorten = sides.some((side) => !powersOf(side, letter) || isLongPower(side, after, letter, { mayCancel: true }));
    return mayShorten && fitsNearZero(height, after, [letter], letters, (one) => old.some((side) => hasInPower(side, one)));
  });
}

/** e, then =1+1+\frac{1}{2}, keeps the first terms of the series for e^x. */
export function isSumForE({ from, to }) {
  const before = lastSide(from[0]);
  const after = lastSide(to);
  const { type, name, base, exponent } = withoutBrackets(before);
  let power = null;
  if (name === 'e') {
    power = v.fromNumber(1);
  } else if (type === 'power' && base.name === 'e') {
    power = valueOf(exponent);
  }
  const claimed = valueOf(after);
  if (after.type !== 'add' || !power || !v.asRational(power) || !claimed) {
    return false;
  }
  let term = v.fromNumber(1);
  let sum = term;
  for (let n = 1; n <= 10; n += 1) {
    term = v.divide(v.multiply(term, power), v.fromNumber(n), () => {});
    sum = v.add(sum, term);
    if (n > 1 && v.equal(sum, claimed)) {
      return true;
    }
  }
  return false;
}

/** \sqrt{26}, then =5+\frac{1}{10}. The one can't be written as a fraction, and the other is one. */
function isNearNumber(exact, near) {
  if (!exact || !near || v.hasLetters(exact) || v.asRational(exact) || !v.asRational(near)) return false;
  return Math.abs(toNumber(near) / toNumber(exact) - 1) < 0.02;
}

/** E^2=p^2c^2+m^2c^4, then E=mc^2+\frac{p^2}{2m}, takes a root and approximates it at once. */
function isRootApproximation(before, to) {
  const [name, after] = to.relations[0].sides;
  if (before.isExpression || to.relations[0].sides.length !== 2 || name.type !== 'letter' || before.relations.length > 1) return false;
  const isSquared = sidesOf(before).some((side) => {
    const powers = powersOf(side, name.name);
    return powers && degree(powers) > 1;
  });
  if (!isSquared || lettersIn(after).has(name.name)) return false;
  const letters = orderOf([before]).filter((letter) => letter !== name.name);
  return letters.some((letter) => lettersIn(after).has(letter) && fitsNearZero((known) => rootNear(before, name.name, letters, known, valueOf(after, known)), after, [letter], letters));
}
function rootNear(line, name, letters, known, near) {
  const roots = solutions([line], [name, ...letters], known).found.map((way) => way.known.get(name)).filter((root) => root && !v.hasLetters(root));
  if (!near || !roots.length) return null;
  const gap = (root) => Math.abs(toNumber(v.subtract(root, near)));
  return roots.reduce((best, root) => (gap(root) < gap(best) ? root : best));
}

function keepsFirstTerms(whole, after) {
  const letters = [...new Set([...lettersIn(whole), ...lettersIn(after)])];
  if (letters.some((letter) => fitsBesideHuge(whole, after, letter, letters))) return true;
  const shared = letters.filter((name) => lettersIn(whole).has(name) && lettersIn(after).has(name));
  const height = (known) => valueOf(whole, known);
  const inPower = (name) => hasInPower(whole, name);
  for (const letter of shared) {
    if (!saysEnough(whole, after, letter, letters)) continue;
    if (powersOf(whole, letter)) {
      if (isLongPower(whole, after, letter) && fitsNearZero(height, after, [letter], letters, inPower)) return true;
    } else if (fitsNearZero(height, after, [letter], letters, inPower) || fitsFarOut(whole, after, letter, letters) || fitsElsewhere(height, after, letter, letters, inPower(letter) ? 8n : 64n)) return true;
  }
  // \frac{1}{1-x-y}, then =1+x+y, with both of them small.
  return shared.some((a, i) => shared.slice(i + 1).some((b) => !powersOf(whole, a) && !powersOf(whole, b) && fitsNearZero(height, after, [a, b], letters, inPower)));
}

/**
 * \frac{3x}{x+1}, then =3x, is right near zero, but it is nearly always wrong cancelling. One term counts only if
 * others canceled out, as in \sqrt{1+x}-1=\frac{x}{2}, or if x is probably small, as beside another letter or beside
 * a decimal, in the \frac{x^2}{0.1-x} of a weak acid.
 */
function saysEnough(whole, after, letter, letters) {
  if (letters.length > 1 || hasInPower(whole, letter) || [...nodes(whole)].some((node) => isBesideDecimal(node, letter)) || isDilution(whole, letter)) return true;
  const powers = powersIn(after, [letter], new Map());
  return !powers || powers.length > 1 || [...nodes(whole)].some((node) => isDifference(node, letter));
}
/** 0.1-x or 2\cdot10^{-3}-x. */
const isBesideDecimal = ({ type, left, right }, letter) =>
  /^(?:add|subtract)$/.test(type) &&
  [[left, right], [right, left]].some(([a, b]) => !lettersIn(a).size && lettersIn(b).has(letter) && [...nodes(a)].some(({ text, base }) => text?.includes('.') || base?.text === '10'));
/** \frac{0.1a^2}{1-a}: a decimal, and a letter taken from a number. */
const isDilution = (whole, letter) => {
  const all = [...nodes(whole)];
  return all.some(({ text }) => text?.includes('.')) && all.some(({ type, left, right }) => type === 'subtract' && !lettersIn(left).size && lettersIn(right).has(letter));
};
/** Whether something like a root is taken away from something else. In \frac{x}{x-1}, only plain powers are. */
function isDifference({ type, left, right }, letter) {
  if (type !== 'subtract' && !(type === 'add' && left.type === 'negate')) return false;
  return [left, right].some((side) => lettersIn(side).has(letter) && !powersOf(side, letter));
}
/** Whether a letter is in an exponent, as in e^x. */
const hasInPower = (tree, letter) => [...nodes(tree)].some(({ type, exponent }) => type === 'power' && lettersIn(exponent).has(letter));

/**
 * (1+x)^5, then =1+5x. With only the last term gone, as in (1+x)^2=1+2x, it is a lost term. With `mayCancel`, 5x is
 * enough for (1+x)^5-1, where the 1 is gone.
 */
function isLongPower(whole, after, letter, { mayCancel = false } = {}) {
  const kept = powersOf(after, letter);
  const isPower = [...nodes(whole)].some(({ type, base, exponent }) => type === 'power' && Number(exponent.text) > 2 && lettersIn(base).has(letter) && withoutBrackets(base).type !== 'letter');
  const enough = kept !== null && (kept.size > 1 || (mayCancel && !powersOf(whole, letter)?.has(0)));
  return isPower && enough && degree(powersOf(whole, letter)) - degree(kept) > 1;
}

// ---- Where the two sides come together ----

const halving = 0.4; // How much faster than the last term the gap must shrink. A whole power is 1, and a root is 0.5.

/** The numbers the other letters get. They only have to differ from each other and from 0. */
const numbersFor = (letters) => new Map(letters.map((name, i) => [name, v.fromNumber(3 + i)]));

/** Whether they come together as some letters go to zero. */
function fitsNearZero(height, after, small, letters, inPower = () => false) {
  const at = (n, d) => new Map([...numbersFor(letters), ...small.map((name, i) => [name, v.fromRational(q.rational(n * BigInt(i + 1), d))])]);
  const last = lastPower(after, small, numbersFor(letters.filter((name) => !small.includes(name)))) ?? shrinks((known) => valueOf(after, known), at) + 1;
  const gap = gapOf(height, after);
  if (small.some((name) => hasInPower(after, name) || inPower(name))) {
    // e^{1/64} would need a 64th root, and the engine stops at the 100th. With e^{0.02x}, only x=1 is simple enough.
    const power = shrinks(gap, at, 8n);
    return (Number.isNaN(power) ? shrinks(gap, at, 1n) : power) > last + halving;
  }
  // The second try is for \frac{1}{1-100x}, where x must be really small.
  return [64n, 4096n].some((d) => shrinks(gap, at, d) > last + halving);
}

/**
 * Whether they come together for huge numbers, as in \sqrt{x^2+1}=x+\frac{1}{2x}. One term alone says too
 * little, and \frac{x^2+1}{x-1}=x+1 only dropped a remainder, so a fraction must keep a term such as \frac{1}{x}.
 */
function fitsFarOut(whole, after, letter, letters) {
  const others = numbersFor(letters.filter((name) => name !== letter));
  const powers = powersIn(after, [letter], others);
  if (!powers || powers.length < 2 || powersIn(whole, [letter], others)) return false;
  if (Math.min(...powers) >= 0 && ![...nodes(whole)].some(({ type }) => type === 'root')) return false;
  const at = (n, d) => new Map([...numbersFor(letters), [letter, v.fromRational(q.rational(d, n))]]);
  return shrinks(gapOf((known) => valueOf(whole, known), after), at, 64n, [1n]) > Math.max(...powers.map((power) => -power)) + halving;
}

/** \frac{1}{e^x-1}, then =e^{-x}: beside a huge e^x, the 1 is nothing. Only where something is divided, or e^{-x} is added, and one term is left. Otherwise e^x(e^x+1)=e^{2x} fits too. */
function fitsBesideHuge(whole, after, letter, letters) {
  const getsSmall = ({ type, right, exponent }) => (type === 'divide' && lettersIn(right).has(letter)) || (type === 'power' && exponent.type === 'negate');
  if (![...nodes(whole)].some(getsSmall) || !hasInPower(whole, letter) || !hasInPower(after, letter)) return false;
  const inExponents = new Set([...nodes(after)].flatMap(({ type, exponent }) => (type === 'power' ? [...nodes(exponent)] : [])));
  if ([...nodes(after)].some((node) => /^(?:add|subtract)$/.test(node.type) && !inExponents.has(node))) return false;
  return [30, -30].some((n) => {
    const known = new Map([...numbersFor(letters), [letter, v.fromNumber(n)]]);
    return sizeAt(() => gapOf((at) => valueOf(whole, at), after)(known)) < 1e-6 * sizeAt(() => valueOf(after, known));
  });
}

/** Whether they come together somewhere else, as in \sqrt{x}=2+\frac{x-4}{4}, near 4. */
function fitsElsewhere(height, after, letter, letters, d) {
  const others = numbersFor(letters);
  const powers = powersOf(after, letter, new Map([...others].filter(([name]) => name !== letter)));
  if (!powers || degree(powers) < 1) return false;
  // The place is nearly always in the new line. If not, it is a number with a neat root.
  const written = [...nodes(after)].filter(({ type }) => /^(?:number|divide|letter)$/.test(type)).map((node) => (node.name === letter ? null : valueOf(node, others)));
  const places = written.filter((value) => value && !v.hasLetters(value) && !v.isZero(value)).flatMap((value) => [value, v.subtract(v.fromNumber(0), value)]);
  return [...[1, 4, 8, 9].map((n) => v.fromNumber(n)), ...places].some((place) => {
    const at = (n, d) => new Map([...others, [letter, v.add(place, v.fromRational(q.rational(n, d)))]]);
    return shrinks(gapOf(height, after), at, d) > degree(powers) + halving;
  });
}

const gapOf = (height, after) => (known) => {
  const values = [height(known), valueOf(after, known)];
  return values.includes(null) ? null : v.subtract(...values);
};

/**
 * How big a value is, or NaN if it has none or is too hard to work out. Here that only means it can't be shown
 * to be an approximation. If the whole check is out of time, the next bit of work stops it anyway.
 */
function sizeAt(work) {
  try {
    const value = work();
    return value ? Math.abs(toNumber(value)) : NaN;
  } catch (error) {
    if (error instanceof Problem) return NaN;
    throw error;
  }
}

/** The power of t that something shrinks like, by halving t. Judged on both sides of zero, and NaN if it has no value there. */
function shrinks(work, at, d = 64n, sides = [1n, -1n]) {
  let least = Infinity;
  for (const side of sides) {
    const [first, second] = [d, 2n * d].map((small) => {
      return sizeAt(() => work(at(side, small)));
    });
    const power = Math.log2(first / second);
    if (Number.isNaN(power)) return NaN;
    least = Math.min(least, power);
  }
  return least;
}

// ---- Which powers a side has ----

/** The highest power of the small letters that was kept, or null if the side isn't a sum of powers. */
function lastPower(after, small, known) {
  const node = withoutBrackets(after);
  // (1+x)(1+x+x^2) is only as good as its shortest bracket.
  const brackets = factorsOf(node).filter((factor) => /^(?:add|subtract)$/.test(factor.type) && small.some((name) => lettersIn(factor).has(name)));
  if (brackets.length > 1) {
    const lasts = brackets.map((factor) => lastPower(factor, small, known));
    return lasts.includes(null) ? null : Math.min(...lasts);
  }
  const powers = powersIn(node, small, known);
  if (!powers) return null;
  // 1+x+y+xy, for two small letters, is right up to x and y.
  return small.length > 1 ? Math.min(...powers.filter((power) => power > 0)) : Math.max(...powers);
}
const factorsOf = (tree) => (tree.type === 'multiply' ? [...factorsOf(withoutBrackets(tree.left)), ...factorsOf(withoutBrackets(tree.right))] : [tree]);

/** The powers of some letters in a sum such as \frac{1}{x}+1+\sqrt{x}, or null if it isn't one. */
function powersIn(tree, letters, known) {
  const value = valueOf(tree, known);
  if (!value || v.isZero(value) || p.terms(value.bottom).length > 1) return null;
  const power = ({ m }) => letters.reduce((sum, name) => sum + toDecimal(p.powerOf(m, name)), 0);
  const [below] = p.terms(value.bottom).map(power);
  return p.terms(value.top).map((term) => power(term) - below);
}
const toDecimal = ({ n, d }) => Number(n) / Number(d);

/** A side as a polynomial in one letter, or null if it isn't one. */
function powersOf(tree, letter, known) {
  const value = valueOf(tree, known);
  return !value || lettersOf(v.fromPolynomial(value.bottom)).includes(letter) ? null : coefficients(value.top, letter);
}
