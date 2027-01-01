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
  const { points } = pointsFor({ from, earlier, beside: readAll(step.beside), assuming, to });
  const valuesOf = (list) => list.map(({ values }) => values.get(letter));
  const left = valuesOf(points.filter((point) => point.proof));
  const kept = valuesOf(points.filter((point) => !point.proof));
  if (left.length === 0 || addsAnswer(to, [...from, ...earlier, ...assuming], letter, kept)) {
    return null;
  }
  return { letter, left, kept };
}

// How far off a rounded answer may be. It is as much as points.mjs allows.
const mostRounding = 0.15;

/** Whether the new line has an answer that doesn't fit every line before it, or may have one. */
function addsAnswer(to, before, letter, kept) {
  const { found, complete } = solutions([to], [letter]);
  if (!complete) {
    return true;
  }
  // x=1.41 after x^{2}=2 keeps an answer and rounds it. That isn't a new one.
  const rounded = kept.filter((answer) => !workOut(to, new Map([[letter, answer]]))?.true).map(toNumber);
  for (const { known } of found) {
    const own = workOut(to, known);
    if (own === null) {
      return true;
    }
    const size = toNumber(known.get(letter));
    const isRounded = rounded.some((answer) => Math.abs(answer - size) <= mostRounding * Math.abs(answer));
    // Solving may suggest a number that isn't an answer.
    if (own.true && !isRounded && !before.every((line) => workOut(line, known)?.true)) {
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
