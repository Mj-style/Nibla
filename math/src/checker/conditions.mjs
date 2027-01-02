// Whether conditions elsewhere on the page, such as 0<x, explain why a step leaves an answer out.
//
// There is one rule. The step has to leave out answers and add none, and every answer it leaves out has to be
// ruled out by a condition. Nothing else is excused here. So this is only about equations with one letter.
import { isOutOfSteps } from '../attempt.mjs';
import { Problem } from '../problem.mjs';
import * as v from '../value.mjs';
import { isEquation, lettersOfAll, readLine } from './line.mjs';
import { maybe, toNumber, valueOf, workOut } from './numbers.mjs';
import { pointsFor, solutions } from './points.mjs';

/**
 * { letter, left, kept }: the answers that a wrong step leaves out, and those it keeps. Null if it isn't a step
 * between equations with one letter, if it adds an answer, or if we can't find every answer of the new line.
 * For the old line, the answers we can find decide.
 */
export function missingAnswers(step) {
  const readAll = (quotes = []) => quotes.map(({ latex }) => readLine(latex));
  const from = readAll(step.from);
  const to = readLine(step.to.latex);
  const letters = lettersOfAll([...from, to]);
  if (letters.size !== 1 || ![...from, to].every((line) => isEquation(line) && !line.continued)) {
    return null;
  }
  const [letter] = letters;
  // A line further up about other letters says nothing about these answers.
  const earlier = readAll(step.earlier).filter((line) => [...line.letters].every((name) => name === letter));
  const assuming = (step.assuming ?? []).map(readLine);
  const beside = readAll(step.beside);
  const { points } = pointsFor({ from, earlier, beside, assuming, to });
  const answers = answersOf(to, letter);
  if (answers === null) {
    return null;
  }
  const before = [...from, ...earlier, ...assuming];
  const isOld = (answer) => before.every((line) => workOut(line, new Map([[letter, answer]]))?.true);
  const { left, kept, added } = pairUp({ points, answers, beside, to, letter, isOld });
  if (left.length === 0 || added) {
    return null;
  }
  return { letter, left, kept };
}

/** The numbers that make an equation true, or null if we can't find them all. */
function answersOf(line, letter) {
  const { found, complete } = solutions([line], [letter]);
  if (!complete) {
    return null;
  }
  const answers = [];
  for (const { known } of found) {
    const own = workOut(line, known);
    if (own === null) {
      return null;
    }
    // Solving may suggest a number that isn't an answer.
    if (own.true) {
      answers.push(known.get(letter));
    }
  }
  return answers;
}

// How far off an answer may be after some rounding on the way, as a part of its size. points.mjs allows more, but
// only to decide whether a step is wrong at all. Here we know that it leaves an answer out.
const mostRounding = 0.02;

/**
 * Sorts the old answers into those the step leaves out and those it keeps, and says whether it adds one.
 *
 * x=1.41 after x^{2}=2 keeps an answer and rounds it. But one number stands for one old answer only. So after
 * (2x-3)(x-2)=0, x=2 is not also 3/2 rounded to a whole number. Other lines under the same equation may give
 * old answers too. What they give can't be given again in another form.
 */
function pairUp({ points, answers, beside, to, letter, isOld }) {
  const left = [];
  const kept = [];
  const close = [];
  for (const { values, proof } of points) {
    const answer = values.get(letter);
    // Several ways to solve the old line may end at the same number.
    if ([...left, ...kept, ...close].some((other) => v.equal(other, answer))) {
      continue;
    }
    const worked = [to, ...beside].map((line) => workOut(line, values));
    if (proof) {
      left.push(answer);
    } else if (worked.some((line) => line === null || line.true)) {
      // A line that has no value here may cover this answer.
      kept.push(answer);
    } else {
      close.push(answer);
    }
  }

  const fresh = answers.filter((answer) => !isOld(answer));
  const others = beside.filter((line) => isEquation(line) && !line.continued).flatMap((line) => answersOf(line, letter) ?? []);
  const free = [...fresh, ...others.filter((answer) => !isOld(answer))];
  const pairs = [];
  for (const old of close) {
    for (const answer of free) {
      if (isNear(old, answer)) {
        pairs.push({ old, answer, gap: Math.abs(toNumber(old) - toNumber(answer)) });
      }
    }
  }
  // The closest ones belong together.
  pairs.sort((a, b) => a.gap - b.gap);
  const used = new Set();
  for (const { old, answer } of pairs) {
    if (!used.has(old) && !used.has(answer)) {
      used.add(old);
      used.add(answer);
    }
  }
  for (const old of close) {
    // In x=\sqrt{2}=1.41 no number makes the whole line true, so there is nothing to pair with.
    if (used.has(old) || answers.length + others.length === 0) {
      kept.push(old);
    } else {
      left.push(old);
    }
  }
  return { left, kept, added: fresh.some((answer) => !used.has(answer)) };
}

/**
 * Whether a new answer may be this old one, rounded: 7.6, 7.5 or 8 for 7.589, but not 6.59. A fraction can be
 * written exactly, so nobody rounds 5/4 to 1.
 */
function isNear(old, answer) {
  const size = toNumber(old);
  const gap = Math.abs(size - toNumber(answer));
  if (gap <= mostRounding * Math.abs(size)) {
    return true;
  }
  const place = lastPlace(answer);
  return gap < place && (place < 1 || v.asRational(old) === null);
}

/** What one more in the last digit of a number is worth: 0.01 for 1.41, 1 for 20, and 0 for \sqrt{2} or 1/3. */
function lastPlace(answer) {
  const exact = v.asRational(answer);
  if (exact === null) {
    return 0;
  }
  // With more digits than this, 2% allows more anyway, unless the number is nearly zero.
  for (let digits = 0; digits <= 6; digits += 1) {
    if (10n ** BigInt(digits) % exact.d === 0n) {
      return 10 ** -digits;
    }
  }
  return 0;
}

/**
 * Whether a list of numbers such as x\in\{2,3\} may be the answers of one of these equations. Then it says
 * nothing about other problems. In x\in\{1,2,3\} the writer may choose from more numbers than the answers.
 */
export function areAnswers({ latex, names }, equations) {
  const list = safely(() => readLine(latex));
  if (list === null) {
    return false;
  }
  const numbers = safely(() => answersOf(list, names[0]));
  if (numbers === null || numbers.length === 0) {
    return false;
  }
  for (const equation of equations) {
    const line = safely(() => readLine(equation));
    if (line === null || !isEquation(line) || line.continued || line.letters.size !== 1 || !line.letters.has(names[0])) {
      continue;
    }
    if (numbers.every((number) => safely(() => workOut(line, new Map([[names[0], number]])))?.true)) {
      return true;
    }
  }
  return false;
}

/**
 * Whether the conditions rule out every answer that was left out. `lines` has what `conditions` in latex.mjs
 * gives for each line.
 *
 * A condition that also rules out an answer the step keeps explains nothing. If it belongs to this problem, the
 * step kept a wrong answer. If it doesn't, the step forgot one.
 */
export function ruleOutAll({ letter, left, kept }, lines) {
  let open = left;
  for (const parts of lines) {
    const tests = parts.filter(({ names }) => isAbout(names, letter)).map(readTest);
    const fits = (test) => kept.every((answer) => test(answer) !== false);
    // What we can't read may rule out any answer. But if the rest of its line doesn't fit, it is about something else.
    const isLineFitting = tests.every(fits);
    for (const test of tests) {
      if (fits(test)) {
        open = open.filter((answer) => {
          const isMet = test(answer);
          return isMet === true || (isMet === null && !isLineFitting);
        });
      }
    }
    if (open.length === 0) {
      return true;
    }
  }
  return false;
}

/** Whether a condition on these letters is about this one alone. One on x_{i} counts for x_{1} too. */
function isAbout([name, ...others], letter) {
  if (others.length > 0 || name === undefined) {
    return false;
  }
  return name === letter || (/_\{[ijkmn]\}$/.test(name) && /_\{\d+\}$/.test(letter) && name.split('_')[0] === letter.split('_')[0]);
}

/** A part of a condition as a test on a number: true, false, or null if we can't tell. */
function readTest({ latex, names: [name], isWhole }) {
  let line = null;
  if (latex !== null) {
    line = safely(() => readLine(latex));
  }
  return (answer) => {
    if (line === null) {
      return null;
    }
    const values = new Map([[name, answer]]);
    if (isWhole) {
      const number = safely(() => valueOf(line.relations[0].sides[0], values));
      if (number === null) {
        return null;
      }
      return v.asRational(number)?.d === 1n;
    }
    return safely(() => workOut(line, values))?.true ?? null;
  };
}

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
