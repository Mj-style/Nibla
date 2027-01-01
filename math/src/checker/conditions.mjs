// Whether a condition elsewhere on the page, such as 0<x, explains a step that looks wrong.
//
// A condition excuses a step that is right for every number we try that meets it. If part of the condition
// can't be read, one number for which the step is right is enough, except for an inequality.
//
// So the question is always which numbers meet the condition. When the usual numbers don't, we look for others:
// near the places where the condition changes, and between them. A page may have many conditions, so the step
// is worked out only once for the usual numbers, and each condition is then tried on those.
import * as p from '../polynomial.mjs';
import * as v from '../value.mjs';
import { isOutOfSteps } from '../attempt.mjs';
import { Problem } from '../problem.mjs';
import * as q from '../rational.mjs';
import { allNodes, isEquation, isInequality, lettersOfAll, readLine } from './line.mjs';
import { maybe, substitute, toNumber, valueOf, workOut } from './numbers.mjs';
import { pointsFor, wholeNumbers } from './points.mjs';
import { waysToBeRight, rightSomewhere } from './quiet.mjs';
import { replaceLetter, rootsOf } from './solve.mjs';

/** `lines` has what `conditions` in latex.mjs gives for each line, and `letters` what `lettersUsed` gives for the step. */
export function excusedByConditions(written, lines, letters) {
  const readAll = (quotes = []) => quotes.map(({ latex }) => readLine(latex));
  const work = {
    from: readAll(written.from),
    earlier: readAll(written.earlier),
    beside: readAll(written.beside),
    assuming: (written.assuming ?? []).map(readLine),
    to: readLine(written.to.latex),
  };
  const tried = pointsFor(work);
  const step = { work, tried, hasCases: hasCases(work), factor: factorBetween(work), ways: null };
  // Most slips are wrong for every number, and no condition can explain those. A root or an absolute value may
  // be right only between two numbers that we haven't tried, or in a case that turns out to have no answer.
  if (!step.tried.points.some((point) => point.holds) && !step.hasCases && step.factor === null) {
    return false;
  }
  if (tried.points.length > 0) {
    step.ways = waysToBeRight(work, tried);
  }
  const names = lettersOfAll([...work.from, work.to]);
  const everything = new Map();
  const seen = new Set();
  for (const { parts, isUnclear } of lines) {
    const about = [];
    const others = [];
    let isPartlyRead = isUnclear;
    let isAboutStep = false;
    for (const part of parts) {
      const usesStep = [...part.letters.used].some((letter) => letters.used.has(letter));
      const condition = readCondition(part);
      if (condition === null) {
        if (usesStep) {
          isPartlyRead = true;
          isAboutStep = true;
        }
      } else if (usesStep) {
        for (const line of inLettersOf(condition.line, names)) {
          about.push({ ...condition, line });
          isAboutStep = true;
        }
      } else {
        // In y>x,\ y<0, the second part matters to x too.
        others.push(condition);
      }
    }
    if (!isAboutStep) {
      continue;
    }
    const groups = about.map((one) => [one]);
    if (about.length + others.length !== 1) {
      groups.push([...about, ...others]);
    }
    for (const group of groups) {
      // A page may say the same thing many times.
      const key = `${isPartlyRead} ${nameOf(group)}`;
      if (!seen.has(key) && explains(step, group, isPartlyRead)) {
        return true;
      }
      seen.add(key);
    }
    for (const one of [...about, ...others]) {
      everything.set(nameOf([one]), one);
    }
  }
  // Two conditions may be needed to rule out two answers. If no number meets them all, they belong to different
  // problems, and together they say nothing.
  const all = [...everything.values()];
  return all.length > 1 && !seen.has(`false ${nameOf(all)}`) && explains(step, all, false);
}

const nameOf = (group) => group.map(({ line, isWhole }) => `${line.latex} ${[...line.letters]} ${isWhole}`).join(' and ');

/** A part of a condition as { line, isWhole }, or null if it can't be read or worked out. */
function readCondition({ latex, isWhole }) {
  if (latex === null) {
    return null;
  }
  const line = maybe(() => readLine(latex));
  if (line === null) {
    return null;
  }
  // Reading may work where working out never does, as for some powers.
  for (const number of [v.fromNumber(2), fraction(1, 4), v.fromNumber(-3), v.fromNumber(25)]) {
    if (safely(() => workOut(line, new Map([...line.letters].map((letter) => [letter, number])))) !== null) {
      return { line, isWhole };
    }
  }
  return null;
}

/** Whether the step is right for the numbers that meet these conditions. */
function explains({ work, tried, hasCases, factor, ways }, conditions, isPartlyRead) {
  const group = [...conditions];
  const known = new Map();
  const meets = (point) => {
    if (!known.has(point)) {
      known.set(point, complete(point.values, group) !== null);
    }
    return known.get(point);
  };
  // Usually a few of the usual numbers show at once that the step is still wrong.
  const isOneEnough = isPartlyRead && !isInequality(work.to);
  let left = null;
  if (ways !== null && !isOneEnough) {
    left = ways.filter(({ wrong }) => !wrong.some(meets));
    if (left.length === 0) {
      return false;
    }
  }
  // Numbers near the conditions may show more than the usual ones do. With one letter, an equation has the same
  // answers whatever we try. And where one right number is enough, more numbers would only find one by chance.
  let near = { points: [], groups: [] };
  const needsMore = !isOneEnough || !tried.points.some(meets);
  if (group.length > 0 && needsMore && (tried.free.size > 0 || !hasEquation(work))) {
    const numbers = numbersFor(group, [...lettersOfAll([...work.from, ...work.earlier])]);
    if (left !== null && !hasEquation(work) && left.every(({ isIn }) => isIn !== null)) {
      // One of these numbers may show it. For a part of the number line, such as the negative numbers, there may be
      // none at all that meet the condition.
      const tested = new Map();
      const isWrong = (values) => {
        if (!tested.has(values)) {
          tested.set(values, pointsFor(work, [values]).points.some((point) => point.proof));
        }
        return tested.get(values);
      };
      const holdsIn = (isIn) => tried.points.some((point) => point.holds && isIn(point.values) && meets(point));
      left = left.filter(({ isIn }) => {
        const inside = numbers.filter(isIn);
        return !inside.some(isWrong) && (inside.length > 0 || holdsIn(isIn));
      });
      if (left.length === 0) {
        return false;
      }
    }
    near = pointsFor(work, numbers);
  }
  // The same number twice doesn't make a step more likely to be right.
  const usualOnes = new Set(tried.points.map(numbersOf));
  const points = [...tried.points, ...near.points.filter((point) => !usualOnes.has(numbersOf(point)))].filter(meets);
  if (points.length === 0) {
    const [before] = work.from;
    // An expression, or what comes after y=, has a value for nearly every number. It can't be a case without an answer.
    if (before.isExpression || before.continued || before.name || complete(new Map(), group) === null) {
      return false;
    }
    if (!isInequality(work.to)) {
      return true;
    }
    return hasCases || (factor !== null && isPositive(factor, group));
  }
  if (!points.some((point) => point.holds)) {
    return false;
  }
  if (points.every((point) => !point.proof)) {
    return true;
  }
  // Nearly every wrong inequality is right for some number, so there one number isn't enough.
  if (isOneEnough) {
    return true;
  }
  const isIn = new Set(points);
  const groups = tried.groups.map((list, i) => [...list, ...(near.groups[i] ?? [])].filter((point) => isIn.has(point)));
  return rightSomewhere(work, { points, groups, free: tried.free });
}

const numbersOf = ({ values }) => [...values].map(([letter, number]) => `${letter}=${toNumber(number)}`).join();

const hasEquation = ({ from, earlier }) => [...from, ...earlier].some((line) => !line.isExpression && !line.continued && isEquation(line));

/** Whether a step may be right in one part of the number line only, or has a case without an answer. */
function hasCases({ from, to }) {
  return [...from, to].some((line) => allNodes(line).some(({ type, exponent }) => type === 'absolute' || type === 'root' || (type === 'power' && exponent.type === 'divide')));
}

/**
 * What an inequality in one letter was multiplied by, or null. From \frac{x+1}{x-3}>2 to x+1<2(x-3) that is -(x-3):
 * the sign was turned, so the step is right where this is positive. It has to be one factor above or below a
 * fraction line, because any two inequalities differ by some fraction.
 */
function factorBetween({ from, to }) {
  if (from.length > 1 || !isInequality(to) || !isInequality(from[0]) || to.letters.size !== 1) {
    return null;
  }
  const gaps = [];
  for (const line of [from[0], to]) {
    const [{ sides, signs }, ...more] = line.relations;
    const values = sides.map((side) => valueOf(side));
    if (more.length > 0 || signs.length > 1 || values.includes(null)) {
      return null;
    }
    if (signs[0].startsWith('>')) {
      gaps.push(v.subtract(values[0], values[1]));
    } else {
      gaps.push(v.subtract(values[1], values[0]));
    }
  }
  if (gaps.some(v.isZero)) {
    return null;
  }
  const factor = v.divide(gaps[1], gaps[0], () => {});
  const isWhole = p.asRational(factor.top) !== null || p.asRational(factor.bottom) !== null;
  if (!isWhole || v.asRational(factor) !== null) {
    return null;
  }
  return factor;
}

/** Whether a value in one letter is above zero for every number we try that meets these conditions. */
function isPositive(factor, group) {
  const [letter] = lettersOfAll(group.map(({ line }) => line));
  const edges = [factor.top, factor.bottom].flatMap((part) => rootsOf(part, letter).roots);
  const numbers = numbersAround(group, letter, new Map(), { more: edges }).map((number) => new Map([[letter, number]]));
  const inside = numbers.filter((values) => complete(values, group) !== null);
  return inside.length > 0 && inside.every((values) => toNumber(maybe(() => substitute(factor, values)) ?? v.fromNumber(0)) > 0);
}

// ---- Numbers that meet conditions ----

const fraction = (n, d) => v.fromRational(q.rational(BigInt(n), BigInt(d)));

/** As `maybe`, but also null for a number that is too big to work out, unless the steps ran out. */
function safely(work) {
  try {
    return maybe(work);
  } catch (error) {
    if (error instanceof Problem && !isOutOfSteps()) {
      return null;
    }
    throw error;
  }
}

function isMet({ line, isWhole }, values) {
  if (!isWhole) {
    return Boolean(safely(() => workOut(line, values))?.true);
  }
  const number = valueOf(line.relations[0].sides[0], values);
  return number !== null && v.asRational(number)?.d === 1n;
}

const mostTries = 200;
// How many numbers inside a condition are enough when we can't work out where it changes.
const mostInside = 24;
/**
 * Numbers for every letter in these conditions, so that they are all met, or null. `values` has the numbers that
 * are chosen already. In y>2x+1 with x=2, that finds a y. With several letters left it may miss some.
 */
function complete(values, group, state = { tries: 0 }) {
  const open = [];
  for (const [i, condition] of group.entries()) {
    const left = [...condition.line.letters].filter((letter) => !values.has(letter));
    if (left.length > 0) {
      open.push({ condition, left });
    } else if (!isMet(condition, values)) {
      // What rules out one number often rules out the next, so look at this one first from now on.
      group.splice(i, 1);
      group.unshift(condition);
      return null;
    }
  }
  if (open.length === 0) {
    return values;
  }
  // A letter that is the only one left in some condition is the easiest to choose.
  const [letter] = (open.find(({ left }) => left.length === 1) ?? open[0]).left;
  const about = open.filter(({ left }) => left.length === 1 && left[0] === letter).map(({ condition }) => condition);
  // Otherwise it has to fit between the letters that are known, or outside them.
  const known = [];
  if (open.some(({ left }) => left.length > 1 && left.includes(letter))) {
    known.push(...values.values(), v.fromNumber(0));
  }
  for (const number of numbersAround(about, letter, values, { more: known, isAnyEnough: true })) {
    state.tries += 1;
    if (state.tries > mostTries) {
      return null;
    }
    const found = complete(new Map([...values, [letter, number]]), group, state);
    if (found !== null) {
      return found;
    }
  }
  return null;
}

// Where a letter doesn't matter, these are what it is. Small, below 1 and negative.
const usual = [[3, 5, 2, 7], [[1, 2], [1, 3], [3, 4], [2, 5]], [-2, -3, -5, -7]].map((row) => row.map((n) => (Array.isArray(n) ? fraction(...n) : v.fromNumber(n))));

/** What to try for the letters of a step, so that they meet these conditions. */
function numbersFor(group, letters) {
  const found = [];
  let rows = usual;
  if (letters.length === 1) {
    rows = usual.slice(0, 1);
  }
  for (const letter of letters) {
    const about = group.filter(({ line }) => line.letters.has(letter));
    if (about.length === 0) {
      continue;
    }
    for (const row of rows) {
      const others = new Map(letters.map((name, i) => [name, row[i % row.length]]));
      others.delete(letter);
      // Small numbers come first. Far outside x^{2}+y^{2}<25 no y is left to find, and looking there takes long.
      const state = { tries: 0 };
      for (const number of numbersAround(about, letter, others)) {
        const start = new Map([[letter, number]]);
        let values = complete(new Map([...others, ...start]), group, state);
        if (values === null && others.size > 0) {
          values = complete(start, group, state);
        }
        if (values !== null) {
          found.push(new Map(letters.map((name) => [name, values.get(name) ?? others.get(name)])));
        }
      }
    }
  }
  return found;
}

/**
 * Numbers for one letter on both sides of every place where these conditions may change, and between those places.
 * `values` has numbers for other letters, and `more` other places to look around. With `isAnyEnough` there are fewer,
 * but if some number meets the conditions, one of these does.
 */
function numbersAround(conditions, letter, values, { more = [], isAnyEnough = false } = {}) {
  const edges = [...more];
  let isSure = true;
  for (const condition of conditions) {
    const { roots, complete: isComplete } = edgesOf(condition, letter, values);
    edges.push(...roots);
    isSure &&= isComplete;
  }
  const sorted = [];
  for (const edge of edges) {
    const size = toNumber(edge);
    if (Number.isFinite(size) && Math.abs(size) < 1e9) {
      // A place such as \sqrt{2} is only looked around, so nearly the right number will do.
      sorted.push({ size, exact: v.asRational(edge) ?? q.rational(BigInt(Math.round(size * 1000)), 1000n) });
    }
  }
  sorted.sort((a, b) => a.size - b.size);
  const numbers = new Map();
  const add = (number) => numbers.set(`${number.n}/${number.d}`, number);
  for (const [i, { exact }] of sorted.entries()) {
    if (i > 0) {
      add(q.multiply(q.add(sorted[i - 1].exact, exact), q.rational(1n, 2n)));
    }
    if (!isAnyEnough || i === 0) {
      add(q.add(exact, q.rational(-1n)));
    }
    if (!isAnyEnough || i === sorted.length - 1) {
      add(q.add(exact, q.one));
    }
    if (!isAnyEnough) {
      add(q.add(exact, q.rational(1n, 10n)));
      add(q.add(exact, q.rational(-1n, 10n)));
    }
    add(exact);
  }
  const found = [...numbers.values()].map(v.fromRational);
  if (isSure && found.length === 0 && isAnyEnough) {
    // The conditions change nowhere, as y^{2}<-5, so any number shows whether they are met.
    found.push(v.fromNumber(0));
  } else if (!isSure || found.length === 0) {
    const whole = wholeNumbers.map(v.fromNumber);
    const inside = [];
    for (const number of whole) {
      if (!isAnyEnough && inside.length < mostInside && conditions.every((condition) => isMet(condition, new Map([...values, [letter, number]])))) {
        // In |x|<3 the only usual number may be 2, and a step can be right for 2 by chance.
        inside.push(number, v.add(number, fraction(1, 10)), v.add(number, fraction(-1, 10)));
      }
    }
    if (inside.length > 0) {
      found.push(...inside);
    } else {
      found.push(...whole);
    }
  }
  return found;
}

/** Where a condition may change, as `rootsOf` gives it. With one letter that is always the same, so it is kept. */
function edgesOf(condition, letter, values) {
  const isAlone = condition.line.letters.size === 1;
  if (isAlone && condition.edges) {
    return condition.edges;
  }
  // A whole number has no such places, so there all whole numbers get a try.
  const found = { roots: [], complete: !condition.isWhole };
  for (const { sides } of condition.line.relations) {
    for (const [i, side] of sides.slice(1).entries()) {
      const [a, b] = [valueOf(sides[i], values), valueOf(side, values)];
      if (a === null || b === null) {
        found.complete = false;
        continue;
      }
      const gap = v.subtract(a, b);
      for (const part of [gap.top, gap.bottom]) {
        const { roots, complete: isComplete } = rootsOf(part, letter);
        found.roots.push(...roots);
        found.complete &&= isComplete;
      }
    }
  }
  if (isAlone) {
    condition.edges = found;
  }
  return found;
}

/**
 * The condition in the letters of the step, or nothing if it is about others. A condition on x, or on x_{i},
 * counts for x_{1} too. One on x_{2} doesn't.
 */
function inLettersOf(line, names) {
  let lines = [line];
  for (const name of line.letters) {
    const [base, label = ''] = name.split('_');
    if (names.has(name) || !/^\{?[a-z]?\}?$/.test(label)) {
      continue;
    }
    const like = [...names].filter((other) => other.startsWith(`${base}_`));
    if (like.length > 0) {
      lines = lines.flatMap((one) =>
        like.map((other) => ({
          ...one,
          relations: replaceLetter(one.relations, name, other),
          letters: new Set([...one.letters].map((letter) => (letter === name ? other : letter))),
        })),
      );
    }
  }
  return lines.filter((one) => [...one.letters].some((letter) => names.has(letter)));
}
