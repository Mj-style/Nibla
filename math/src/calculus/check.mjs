// Decides whether an answer is right, by trying numbers. Every calculus answer goes through here.
//
// An answer is checked after it has been written as LaTeX and read back, so a mistake by
// Compute Engine, by the writer or in between can't reach the page. If the numbers can't
// settle it, Nibla says it can't do the problem.
import { Problem } from '../problem.mjs';
import { lettersIn } from '../read.mjs';
import * as t from './tree.mjs';
import { workOut } from './numbers.mjs';
import { areaUnder, beside } from './quadrature.mjs';
import { tick } from './clock.mjs';
import { isNeverNegative } from './tidy.mjs';

// Numbers of every size, because ln(x-1000) and arcsin(50x) only have values in some places.
const places = [0.3137, -0.4241, 0.7193, -0.8831, 1.1371, -1.3719, 1.6173, 2.4142, -2.7411, 3.3019, 4.4721, -4.9303, 5.7431, -7.3891, 8.1649, 11.1803, -13.0767, 17.3205, 29.4392, -37.2677, 61.7443, 123.4567, -271.8281, 0.0517, -0.0823, 0.0071, -0.0113, 0.00053, 1234.567, -3141.59, 12345.67, 101234.5]; // prettier-ignore
// The other letters get ordinary sizes, and now and then a small or a big one.
const parameters = [1.3247, 0.6931, 2.2361, 17.7245, 0.8862, 2.8284, 0.0614, 0.4769, 6.9021, 3.1463, 53.7391, 1.5029];
// For functions such as arccos(20x-90), which only have a value in a narrow gap.
const closer = Array.from({ length: 1200 }, (_, i) => (i % 2 ? 1 : -1) * 0.01713 * (i + 0.4));
const enough = 5;

const unsure = (why) => new Problem('unsupported', `could not check the answer: ${why}`);

/** 'same', 'different', or 'unclear' if rounding hides the difference. */
function compare(a, b, size = 0) {
  const scale = Math.max(Math.abs(a.value), Math.abs(b.value), size);
  const slack = a.error + b.error;
  if (Math.abs(a.value - b.value) <= 1e-9 * scale + slack) return slack <= 1e-7 * scale || scale === 0 ? 'same' : 'unclear';
  return 'different';
}
const exists = ({ value }) => Number.isFinite(value);

const mostLetters = 4;
/** Every mix of signs for a few letters. For more, a spread of mixes. */
function signMixes(names) {
  const all = 2 ** Math.min(names.length, mostLetters);
  return Array.from({ length: all }, (_, mix) => names.map((_, i) => ((mix >> i % mostLetters) & 1 ? -1 : 1)));
}
const fill = (names, round, signs) => Object.fromEntries(names.map((name, i) => [name, parameters[(i * 5 + round * 7) % parameters.length] * signs[i]]));

// ---- What an answer needs ----

const even = (index) => !index || t.asFraction(index)?.n % 2n === 0n;
/** Everything that must hold for each part of a tree to have a value, as { left, sign } compared with 0. */
export function needs(tree) {
  const found = [];
  const require = (part, sign) => {
    if (sign === '!=') {
      // x(x-1)^2 isn't 0 when x and x-1 aren't.
      if (part.type === 'group' || part.type === 'negate' || part.type === 'absolute' || part.type === 'root') return require(part.inside, sign);
      if (part.type === 'multiply') return [part.left, part.right].forEach((side) => require(side, sign));
      if (part.type === 'divide') return require(part.left, sign);
      if (part.type === 'power') return part.base.name === 'e' ? undefined : require(part.base, sign);
    }
    if (part.type === 'group') return require(part.inside, sign);
    // sqrt(x) is above 0 when x is.
    if (part.type === 'root' && sign === '>') return require(part.inside, sign);
    found.push({ left: part, sign });
  };
  for (const node of t.nodes(tree)) {
    if (node.type === 'divide') require(node.right, '!=');
    if (node.type === 'root' && even(node.index)) require(node.inside, '>=');
    if (node.type === 'power' && node.base.name !== 'e') {
      const exact = t.asFraction(node.exponent);
      if (!exact) require(node.base, '>');
      else if (exact.d % 2n === 0n) require(node.base, exact.n < 0n ? '>' : '>=');
      else if (exact.n <= 0n) require(node.base, '!=');
    }
    if (node.type !== 'function') continue;
    if (node.name === 'ln' || node.name === 'log') require(node.inside, '>');
    if (node.name === 'tan' || node.name === 'sec') require(t.call('cos', node.inside), '!=');
    if (node.name === 'cot' || node.name === 'csc') require(t.call('sin', node.inside), '!=');
    if (node.name === 'arcsin' || node.name === 'arccos') {
      require(t.add(t.one, node.inside), '>=');
      require(t.subtract(t.one, node.inside), '>=');
    }
  }
  return found;
}

const holds = { '!=': (n) => n !== 0, '>': (n) => n > 0, '>=': (n) => n >= 0 };
/** Whether a need is met at some numbers, or null if it can't be told. Too close to 0 to tell counts as 0. */
function isMet({ left, sign }, letters) {
  const { value, error } = workOut(left, letters);
  return Number.isNaN(value) ? null : holds[sign](Math.abs(value) <= error ? 0 : value);
}

/** Where f is 0 or as good as 0 between two numbers. f gives plain numbers. */
function zerosBetween(f, start, end) {
  const found = [];
  const steps = 1200;
  const width = (end - start) / steps;
  let [far, near] = [NaN, NaN];
  for (let i = 0; i <= steps; i++) {
    if (i % 100 === 0) tick();
    const at = i === steps ? end : start + width * i;
    const now = f(at);
    if (now === 0) found.push(at);
    else if (near * now < 0) {
      let [low, high] = [at - width, at];
      for (let j = 0; j < 60; j++) {
        const middle = (low + high) / 2;
        if (f(middle) * near > 0) low = middle;
        else high = middle;
      }
      found.push((low + high) / 2);
    } else if (Math.abs(near) <= Math.abs(far) && Math.abs(near) <= Math.abs(now)) {
      // It turns around without crossing, as x^2-2x+1 does at 1.
      let [low, high] = [at - 2 * width, at];
      for (let j = 0; j < 100; j++) {
        const [a, b] = [low + (high - low) * 0.382, low + (high - low) * 0.618];
        if (Math.abs(f(a)) < Math.abs(f(b))) high = b;
        else low = a;
      }
      if (Math.abs(f((low + high) / 2)) < 1e-10 * Math.max(1, Math.abs(far), Math.abs(now))) found.push((low + high) / 2);
    }
    [far, near] = [near, now];
  }
  return found;
}
const ranges = [30, 1000, 40000];

/**
 * What must be added to an answer because the question needs it and the answer doesn't show it:
 * (x^2-1)/(x-1) is only x+1 where x isn't 1. `samples` are letters to try.
 * `gaps` says for a need whether single missing points count, as they do there.
 */
export function hiddenNeeds(question, answer, samples, gaps) {
  const at = (letters) => workOut(answer, letters).value;
  /** Whether the answer carries on smoothly past a point where the question has a gap. */
  const crosses = (letters, name, zero) => {
    const [near, nearer] = [1e-5, 1e-9].map((step) => at({ ...letters, [name]: zero + step * Math.max(1, Math.abs(zero)) }));
    return Math.abs(near - nearer) < 0.1 * (1 + Math.min(Math.abs(near), Math.abs(nearer)));
  };
  const shown = new Set(needs(answer).map(({ left, sign }) => sign + t.spelled(left)));
  return needs(question).filter((need) => {
    const names = [...lettersIn(need.left)];
    if (!names.length || shown.has(need.sign + t.spelled(need.left))) return false;
    if (samples.some((letters) => isMet(need, letters) === false && Number.isFinite(at(letters)))) return true;
    if (need.sign !== '!=' || !gaps(need)) return false;
    return samples.slice(0, 2).some((letters) =>
      names.some((name) => {
        const f = (value) => workOut(need.left, { ...letters, [name]: value }).value;
        return ranges.some((range) => zerosBetween(f, -range, range).some((zero) => crosses(letters, name, zero)));
      }),
    );
  });
}

// ---- Checking ----

const othersIn = (trees, x) => [...lettersIn(trees)].filter((name) => name !== x).sort();
const allMet = (conditions, letters) => conditions.every((need) => isMet(need, letters));

/**
 * Fails unless two trees agree wherever the first one has a value and the conditions hold.
 * `x` is the letter that matters most, if there is one. Gives back the numbers it tried.
 */
export function checkEqual(question, answer, x = null, conditions = []) {
  const others = othersIn([question, answer], x);
  const samples = [];
  const settled = new Set();
  const mixes = signMixes(others);
  const constant = !x && !others.length;
  const at = x ? [...places, ...closer] : constant ? [0] : parameters;
  for (const [round, place] of at.entries()) {
    if (round >= places.length && settled.size >= enough) break;
    tick();
    for (const signs of round < places.length ? mixes : mixes.slice(0, 1)) {
      const letters = { ...fill(others, round, signs), ...(x && { [x]: place }) };
      const a = workOut(question, letters);
      if (round < places.length) samples.push(letters);
      if (!exists(a) || !allMet(conditions, letters)) continue;
      const b = workOut(answer, letters);
      if (!exists(b)) throw unsure('it has no value where the question has one');
      const verdict = compare(a, b);
      if (verdict === 'different') throw unsure('the numbers differ');
      if (verdict === 'same') settled.add(place);
    }
  }
  if (settled.size < (constant ? 1 : enough)) throw unsure('too few numbers settle it');
  return { samples };
}

/** Fails if an antiderivative has no value at one of the samples where the function has one. */
export function checkCovers(inside, antiderivative, samples, conditions) {
  for (const letters of samples) {
    if (exists(workOut(inside, letters)) && !exists(workOut(antiderivative, letters)) && allMet(conditions, letters)) {
      throw unsure('the integral misses part of the line');
    }
  }
}

/** Whether something has a value for at least one of the numbers tried. */
export const existsSomewhere = (tree, x) => {
  const others = othersIn(tree, x);
  return [...places, ...closer].some((place, round) => signMixes(others).some((signs) => exists(workOut(tree, { ...fill(others, round, signs), [x]: place }))));
};

/** The limits of a definite integral as plain numbers. */
export const limitsOf = ({ from, to }, letters = {}) =>
  [from, to].map((limit) => (limit.type === 'infinity' ? (limit.negative ? -Infinity : Infinity) : workOut(limit, letters).value));

/** Squeezes an endless range into numbers we can walk through: 0 to 1 becomes 0 to infinity. */
function walk(start, end) {
  if (Number.isFinite(start) && Number.isFinite(end)) return { place: (s) => s, range: [start, end] };
  const bend = (s) => s / (1 - Math.abs(s));
  const unbend = (x) => (Number.isFinite(x) ? x / (1 + Math.abs(x)) : Math.sign(x) * 0.99999);
  return { place: bend, range: [unbend(start), unbend(end)] };
}

/**
 * Adds up a definite integral between places where the function might break, and looks closely
 * at each. Gives { area, size }, or { endless: true } if a break has no finite area beside it.
 * Null if it can't tell. `height` is another function to add up, cut in the same places.
 */
export function area(node, letters = {}, { height = null, pieces = 2 } = {}) {
  const { inside, variable } = node;
  const [first, last] = limitsOf(node, letters);
  if (Number.isNaN(first) || Number.isNaN(last)) return null;
  const inner = { ...letters };
  const exactly = (at) => {
    inner[variable] = at;
    return workOut(inside, inner);
  };
  const f = height ?? ((at) => exactly(at).value);
  if (first === last) return areaUnder(f, first, last);
  const [start, end] = [Math.min(first, last), Math.max(first, last)];
  const { place, range } = walk(start, end);
  const breaks = new Set();
  for (const { left } of needs(inside)) {
    if (!t.has(left, variable)) continue;
    const g = (s) => workOut(left, { ...letters, [variable]: place(s) }).value;
    for (const zero of zerosBetween(g, ...range)) breaks.add(Math.min(end, Math.max(start, place(zero))));
  }
  if (breaks.size > 60) return null;
  // The same break can be found twice, a hair apart.
  const apart = (a, b) => Math.abs(a - b) > 1e-9 * Math.max(1, Math.abs(a));
  const inOrder = [...breaks].sort((a, b) => a - b).filter((at, i, all) => i === 0 || apart(all[i - 1], at));
  for (const at of height ? [] : inOrder) {
    for (const side of [-1, 1]) {
      if (side < 0 ? !apart(at, start) : !apart(at, end)) continue;
      const found = beside(exactly, at, side);
      if (found === 'endless') return { endless: true };
      if (found === 'unclear') return null;
    }
  }
  const edges = [start, ...inOrder.filter((at) => apart(at, start) && apart(at, end)), end];
  const total = { area: 0, size: 0 };
  for (let i = 1; i < edges.length; i++) {
    const piece = areaUnder(f, edges[i - 1], edges[i], pieces);
    if (!piece) return null;
    total.area += piece.area;
    total.size += piece.size;
  }
  return first > last ? { ...total, area: -total.area } : total;
}

/**
 * Fails unless a definite integral agrees with the area added up, wherever the conditions hold.
 * `hasEnd` is for when we already know that the area has an end, so an area too hard to add up can be skipped.
 */
export function checkArea(node, answer, conditions = [], hasEnd = false) {
  const others = othersIn([node.inside, node.from, node.to, answer], node.variable);
  const samples = [];
  let settled = 0;
  const rounds = others.length ? Math.max(4, Math.floor(12 / others.length)) : 1;
  for (let round = 0; round < rounds; round++) {
    for (const signs of signMixes(others)) {
      const letters = fill(others, round, signs);
      samples.push(letters);
      if (!allMet(conditions, letters)) continue;
      const under = area(node, letters);
      if (hasEnd && under === null) continue;
      const found = workOut(answer, letters);
      // Something this big or small can't be told by adding up decimals.
      if (others.length && under === null && Math.abs(found.value) > 1e12) continue;
      if (!under || under.endless || !exists(found)) throw unsure('the area does not settle');
      const verdict = compare({ value: under.area, error: under.size * 1e-9 }, found, under.size);
      if (verdict === 'different' || (verdict === 'unclear' && !others.length)) throw unsure('the area differs');
      if (verdict === 'same') settled += 1;
    }
  }
  if (settled < (others.length ? enough : 1)) throw unsure('too few numbers settle it');
  return { samples };
}

/**
 * Whether the other letters could decide if a definite integral has a value, as a does in
 * 1/(x-a). We refuse those, because trying a few values of a can't show where it goes wrong.
 */
export function dependsOnLetters({ inside, variable, from, to }) {
  const mixes = (tree) => t.has(tree, variable) && othersIn(tree, variable).length > 0;
  const isEndless = from.type === 'infinity' || to.type === 'infinity';
  const limitsVary = lettersIn([from, to]).size > 0;
  if (needs(inside).some(({ left }) => t.has(left, variable) && (limitsVary || mixes(left)) && !isNeverNegative(left))) return true;
  return [...t.nodes(inside)].some((node) => {
    if (node.type !== 'power' || !othersIn(node, variable).length) return false;
    // x^n near 0, and e^{-ax} far away.
    if (isEndless && t.has(node.exponent, variable)) return true;
    return t.has(node.base, variable) && lettersIn(node.exponent).size > 0;
  });
}

/** Why a tree without letters has no value: 'undefined', 'not-real', or null if it has one. */
export function whyNothing(tree) {
  if (exists(workOut(tree))) return null;
  const broken = needs(tree).filter((need) => isMet(need, {}) === false);
  if (!broken.length) return 'too-big';
  return broken.every(({ left, sign }) => sign !== '!=' && workOut(left).value < 0) ? 'not-real' : 'undefined';
}
/** The same for the parts without letters of a tree that may have some. */
export function whyNever(tree) {
  const broken = needs(tree).filter(({ left }) => !lettersIn(left).size).find((need) => isMet(need, {}) === false);
  return broken && (broken.sign !== '!=' && workOut(broken.left).value < 0 ? 'not-real' : 'undefined');
}
