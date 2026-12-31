// Whether a condition elsewhere on the page, such as 0<x, explains a step that looks wrong.
//
// A condition excuses a step that is right for every number we try that meets it. If part of the condition
// can't be read, one number for which the step is right is enough, except for an inequality.
import * as v from '../value.mjs';
import { allNodes, isInequality, lettersOfAll, readLine } from './line.mjs';
import { maybe, valueOf } from './numbers.mjs';
import { pointsFor } from './points.mjs';
import { rightSomewhere } from './quiet.mjs';
import { replaceLetter } from './solve.mjs';

/** `lines` has what `conditions` in latex.mjs gives for each line, and `letters` what `lettersUsed` gives for the step. */
export function excusedByConditions(step, lines, letters) {
  const readAll = (quotes = []) => quotes.map(({ latex }) => readLine(latex));
  const work = {
    from: readAll(step.from),
    earlier: readAll(step.earlier),
    beside: readAll(step.beside),
    assuming: (step.assuming ?? []).map(readLine),
    to: readLine(step.to.latex),
  };
  // Most slips are wrong for every number, and no condition can explain those. A root or an absolute value may
  // be right only between two numbers that we haven't tried, or in a case that turns out to have no answer.
  if (!pointsFor(work).points.some((point) => point.holds) && !hasCases(work)) {
    return false;
  }
  const names = lettersOfAll([...work.from, work.to]);
  const everything = [];
  for (const { parts, isUnclear } of lines) {
    const read = [];
    let isPartlyRead = isUnclear;
    let isAboutStep = false;
    for (const part of parts) {
      if (![...part.letters.used].some((letter) => letters.used.has(letter))) {
        continue;
      }
      let line = null;
      if (part.latex !== null) {
        line = maybe(() => readLine(part.latex));
      }
      if (line === null) {
        isPartlyRead = true;
        isAboutStep = true;
        continue;
      }
      for (const fitted of inLettersOf(line, names)) {
        read.push({ line: fitted, isWhole: part.isWhole });
        isAboutStep = true;
      }
    }
    if (!isAboutStep) {
      continue;
    }
    const groups = read.map((one) => [one]);
    if (read.length !== 1) {
      groups.push(read);
    }
    for (const group of groups) {
      if (explains(work, group, isPartlyRead)) {
        return true;
      }
    }
    everything.push(...read);
  }
  // Two conditions may be needed to rule out two answers. If no number meets them all, they belong to different
  // problems, and together they say nothing.
  return everything.length > 1 && explains(work, everything, false);
}

/** Whether the step is right for the numbers that meet these conditions. */
function explains(work, conditions, isPartlyRead) {
  const { points, groups, free } = pointsFor({ ...work, earlier: [...work.earlier, ...conditions.filter(({ isWhole }) => !isWhole).map(({ line }) => line)] });
  const fits = ({ values }) => conditions.every(({ line, isWhole }) => !isWhole || isWholeNumber(valueOf(line.relations[0].sides[0], values)));
  const tried = { points: points.filter(fits), groups: groups.map((group) => group.filter(fits)), free };
  if (tried.points.length === 0) {
    // This case has no answer, or the condition was too hard to work out. A plain inequality has no such cases.
    return conditions.length < 2 && (!isInequality(work.to) || hasCases(work));
  }
  if (!tried.points.some((point) => point.holds)) {
    return false;
  }
  if (tried.points.every((point) => !point.proof)) {
    return true;
  }
  // Nearly every wrong inequality is right for some number, so there one number isn't enough.
  if (isPartlyRead && !isInequality(work.to)) {
    return true;
  }
  return rightSomewhere(work, tried);
}

function isWholeNumber(value) {
  const number = value && v.asRational(value);
  return Boolean(number) && number.d === 1n;
}

/** Whether a step may be right in one part of the number line only, or has a case without an answer. */
function hasCases({ from, to }) {
  return [...from, to].some((line) => allNodes(line).some(({ type, exponent }) => type === 'absolute' || type === 'root' || (type === 'power' && exponent.type === 'divide')));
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
