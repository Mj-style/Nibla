// Decides whether an answer is right, by trying numbers. Every calculus answer goes through here.
//
// An answer is checked after it has been written as LaTeX and read back, so a mistake by
// Compute Engine, by the writer or in between can't reach the page. If the numbers can't
// settle it, Nibla says it can't do the problem.
import { Problem } from '../problem.mjs';
import { lettersIn } from '../read.mjs';
import * as t from './tree.mjs';
import { workOut } from './numbers.mjs';
import { areaUnder } from './quadrature.mjs';

// Numbers of every size, because ln(x-1000) and arcsin(50x) only have values in some places.
const places = [0.3137, -0.4241, 0.7193, -0.8831, 1.1371, -1.3719, 1.6173, 2.4142, -2.7411, 3.3019, 4.4721, -4.9303, 5.7431, -7.3891, 8.1649, 11.1803, -13.0767, 17.3205, 29.4392, -37.2677, 61.7443, 123.4567, -271.8281, 0.0517, -0.0823, 0.0071, -0.0113, 0.00053, 1234.567, -3141.59, 12345.67, 101234.5]; // prettier-ignore
const parameters = [1.3247, 0.6931, 2.2361, 1.7725, 0.8862, 2.8284, 1.1447, 0.4769, 1.9021, 3.1463, 0.7391, 2.5029];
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

/** Values for the other letters. `signs` says which of them are negative. */
const fill = (names, round, signs) => Object.fromEntries(names.map((name, i) => [name, parameters[(i * 5 + round * 7) % parameters.length] * (signs.has(name) ? -1 : 1)]));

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
/** Whether a need is met at some numbers. Too close to 0 to tell counts as 0. */
const isMet = ({ left, sign }, letters) => {
  const { value, error } = workOut(left, letters);
  return Number.isNaN(value) ? null : holds[sign](Math.abs(value) <= error ? 0 : value);
};

/** Where a tree is 0 or as good as 0, as x runs over the usual numbers. */
function zeros(tree, x, others) {
  const f = (at) => workOut(tree, { ...others, [x]: at }).value;
  const found = [];
  const steps = 1200;
  let [far, near] = [NaN, NaN];
  for (let i = 0; i <= steps; i++) {
    const at = -30 + (60 * i) / steps;
    const width = 60 / steps;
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
      if (Math.abs(f((low + high) / 2)) < 1e-10) found.push((low + high) / 2);
    }
    [far, near] = [near, now];
  }
  return found;
}

/**
 * What must be added to an answer because the question needs it and the answer doesn't show it:
 * (x^2-1)/(x-1) is only x+1 where x isn't 1. `samples` are letters to try.
 * `gaps` is whether single missing points count, as they do there.
 */
export function hiddenNeeds(question, answer, samples, gaps) {
  const at = (letters) => workOut(answer, letters).value;
  const shows = (letters) => Number.isFinite(at(letters));
  /** Whether the answer carries on smoothly past a point where the question has a gap. */
  const crosses = (letters, name, zero) => {
    const [near, nearer] = [1e-5, 1e-9].map((step) => at({ ...letters, [name]: zero + step * Math.max(1, Math.abs(zero)) }));
    return Math.abs(near - nearer) < 0.1 * (1 + Math.min(Math.abs(near), Math.abs(nearer)));
  };
  return needs(question).filter((need) => {
    const names = [...lettersIn(need.left)];
    if (!names.length) return false;
    if (samples.some((letters) => isMet(need, letters) === false && shows(letters))) return true;
    if (!gaps || need.sign !== '!=') return false;
    return samples.slice(0, 2).some((letters) => names.some((name) => zeros(need.left, name, letters).some((zero) => crosses(letters, name, zero))));
  });
}

// ---- Checking ----

/**
 * Whether two trees agree wherever the first one has a value.
 * Fails unless enough numbers settle it. Gives back all the letters it tried.
 */
function agree(first, second, x, others, signs) {
  const samples = [];
  const settled = new Set();
  let firstHadValue = false;
  for (const [round, at] of (x ? [...places, ...closer] : parameters).entries()) {
    if (round >= places.length && settled.size >= enough) break;
    const letters = { ...fill(others, round, signs), ...(x && { [x]: at }) };
    samples.push(letters);
    const [a, b] = [workOut(first, letters), workOut(second, letters)];
    if (!exists(a)) continue;
    firstHadValue = true;
    if (!exists(b)) return { verdict: 'missing', samples };
    const verdict = compare(a, b);
    if (verdict === 'different') return { verdict, samples };
    if (verdict === 'same') settled.add(at);
    if (!x && !others.length) break;
  }
  const isEnough = settled.size >= (x || others.length ? enough : 1);
  return { verdict: isEnough ? 'same' : firstHadValue ? 'unclear' : 'empty', samples };
}

/**
 * Runs `test` with other letters positive and negative. Gives back the letters that must be
 * positive for the answer to hold, or fails if it doesn't hold even then.
 */
function overSigns(others, test) {
  const samples = [];
  const run = (signs) => {
    const result = test(signs);
    samples.push(...result.samples);
    return result.verdict;
  };
  const start = run(new Set());
  if (start !== 'same') throw unsure(start);
  // 'empty' means the question itself has no value there, so nothing is claimed.
  const fine = (verdict) => verdict === 'same' || verdict === 'empty';
  const positive = others.filter((name) => !fine(run(new Set([name]))));
  const free = others.filter((name) => !positive.includes(name));
  if (free.length > 1 && !fine(run(new Set(free)))) throw unsure('it depends on the other letters');
  return { positive, samples };
}

const othersIn = (trees, x) => [...lettersIn(trees)].filter((name) => name !== x).sort();

/** Two trees that should be equal. `x` is the letter that matters most, if there is one. */
export function checkEqual(question, answer, x = null) {
  const others = othersIn([question, answer], x);
  return overSigns(others, (signs) => agree(question, answer, x, others, signs));
}

/** A definite integral, by adding up the area. */
export function checkArea({ inside, variable, from, to }, answer) {
  const others = othersIn([inside, from, to, answer], variable);
  const rounds = others.length ? 3 : 1;
  return overSigns(others, (signs) => {
    const samples = [];
    for (let round = 0; round < rounds; round++) {
      const letters = fill(others, round, signs);
      samples.push(letters);
      const under = area({ inside, variable, from, to }, letters);
      if (!under) return { verdict: 'unclear', samples };
      const found = workOut(answer, letters);
      if (!exists(found)) return { verdict: 'missing', samples };
      const verdict = compare({ value: under.area, error: under.size * 3e-8 }, found, under.size);
      if (verdict !== 'same') return { verdict, samples };
    }
    return { verdict: 'same', samples };
  });
}

export function area({ inside, variable, from, to }, letters = {}) {
  const limit = (tree) => (tree.type === 'infinity' ? (tree.negative ? -Infinity : Infinity) : workOut(tree, letters).value);
  const [start, end] = [limit(from), limit(to)];
  if (Number.isNaN(start) || Number.isNaN(end)) return null;
  const inner = { ...letters };
  return areaUnder(
    (at) => {
      inner[variable] = at;
      const { value } = workOut(inside, inner);
      return value;
    },
    start,
    end,
  );
}

/** Why a tree without letters has no value: 'undefined', 'not-real', or null if it has one. */
export function whyNothing(tree) {
  if (exists(workOut(tree))) return null;
  const broken = needs(tree).filter((need) => isMet(need, {}) === false);
  if (!broken.length) return 'too-big';
  return broken.every(({ left, sign }) => sign !== '!=' && workOut(left).value < 0) ? 'not-real' : 'undefined';
}
