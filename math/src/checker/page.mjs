// Finds the step that ends at one line of a page, and checks it.
import { conditions, definitions, insideRootsAndLogs, isContinued, isStatement, lettersUsed, mattersTo, numbersIn, remarks } from '../../../formats/latex.mjs';
import { attempt, isOutOfSteps } from '../attempt.mjs';
import { check, idMaker } from './check.mjs';
import { isEquation, readLine } from './line.mjs';
import { workOut } from './numbers.mjs';
import { orderOf, solutions } from './points.mjs';
import { usesEquation } from './quiet.mjs';

const unsure = { verdict: 'unsure' };
// All the other readings of a page share this much work, which is about a second. A page can have many lines
// that need one, and with a limit for each they would add up.
const mostSteps = 250000;
// One reading may not spend all of it on explaining. No step in our test sets needs more than 60000.
const mostToExplain = 100000;

/** Checks one line of a page in the shared format against the lines it follows. */
export function checkLine(page, id, options) {
  // Without a way to make ids this throws, even if there is nothing to check at this line.
  idMaker(options);
  const step = stepTo(page, id);
  if (!step) return unsure;
  const answer = check(step, options);
  if (answer.verdict !== 'slip') return answer;
  // Something else on the page may show what the writer had in mind. If the step isn't a slip
  // once that is counted, stay quiet.
  if (mayBeExcused(page, step, options)) {
    return unsure;
  }
  return answer;
}

/**
 * Whether another reading of the page makes the step fine, or might. If the steps run out before every
 * reading is checked, nobody knows, so the answer is yes and the step isn't marked.
 */
function mayBeExcused(page, step, { onError, explainSteps = mostToExplain } = {}) {
  const errors = [];
  const readingOptions = {
    // Nobody sees the hints made here, so they don't use up the caller's ids.
    newId: () => 'not shown',
    // Kept for later, so that an error the caller throws isn't taken for a limit that was reached.
    onError: (error) => errors.push(error),
  };
  const excused = attempt(() => {
    if (leavesOutAnswers(step, readingOptions) && explainsMissingAnswer(page, step, readingOptions)) {
      return true;
    }
    if (usesOtherLine(page, step)) {
      return true;
    }
    for (const { step: other, excuses } of otherReadings(page, step)) {
      // Explaining is most of the work, and here only the verdict counts.
      let steps = 0;
      if (needsExplaining(other)) {
        steps = Math.min(explainSteps, mostToExplain);
      }
      const { verdict } = check(other, { ...readingOptions, explainSteps: steps });
      if (isOutOfSteps() || excuses.includes(verdict)) {
        return true;
      }
    }
    // Looking for the readings takes steps too, and may have missed one.
    return isOutOfSteps();
  }, mostSteps);
  if (onError) {
    for (const error of errors) {
      onError(error);
    }
  }
  // Too much work in between gives a problem instead of an answer.
  return excused !== false;
}

// Words about signs, or about leaving an answer out. Other words, such as a title, excuse nothing.
const saysWhy = /negative|positive|nonzero|non-zero|reject|invalid|notvalid|impossible|notpossible|ignore|discard|extraneous/i;

/** Whether the new line is right as far as it goes, such as x=5 after x^2-4x-5=0. Then only another answer is missing. */
function leavesOutAnswers({ from, to }, options) {
  if (from.length > 1 || isContinued(to.latex) || lettersOf(to.latex)?.size !== 1) {
    return false;
  }
  return check({ from: [to], to: from[0] }, options).verdict === 'holds';
}

/** Whether the page says, in words or in another way, where the missing answers went. */
function explainsMissingAnswer(page, step, options) {
  const [letter] = lettersOf(step.to.latex);
  const letters = lettersUsed([step.to.latex]);
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  const answers = new Map();
  const allowed = [];
  for (const line of page.lines) {
    if (!line.reading || quotes.some((quote) => quote.line === line.id)) {
      continue;
    }
    const { latex } = line.reading;
    // \text{t is positive}, or \text{length}>0.
    const { words, letters: about, hasNoLetter } = remarks(latex);
    if (saysWhy.test(words) || hasNoLetter || [...about].some((name) => letters.used.has(name))) {
      return true;
    }
    // After y=\sqrt{t}, t can't be negative.
    for (const inside of insideRootsAndLogs(latex)) {
      if (lettersOf(inside)?.has(letter)) {
        allowed.push({ line: line.id, latex: `${inside}\\ge0` });
      }
    }
    // x=-1\text{ (reject)}, x_{2}=-1 or x=-1,\ y=3 name the other answer. So does -1 or (-1,3) below this line.
    for (const { value } of valuesIn(line, letters)) {
      answers.set(value, line.id);
    }
    if (isBelow(page, line, step.to.line)) {
      for (const value of numbersIn(latex)) {
        answers.set(value, line.id);
      }
    }
  }
  // Only real answers count. Otherwise any number on the page could stand for the missing one.
  const beside = [...(step.beside ?? [])];
  for (const [value, line] of answers) {
    const answer = { line, latex: `${letter}=${value}` };
    if (lettersOf(value)?.size === 0 && check({ from: [answer], to: step.from[0] }, options).verdict === 'holds') {
      beside.push(answer);
    }
  }
  const other = { ...step, earlier: [...(step.earlier ?? []), ...allowed], beside };
  return check(other, options).verdict !== 'slip';
}

/**
 * Whether the verdict on a step can depend on its explanation. That is only so for an equation or inequality
 * with several letters after a single line, which may be a new one instead of a slip (`looksNew` in quiet.mjs).
 */
function needsExplaining(step) {
  const letters = lettersOf(step.to.latex);
  const hasOneLetter = letters !== null && letters.size < 2;
  return step.from.length === 1 && !isContinued(step.to.latex) && !hasOneLetter;
}

/** The step that ends at a line, or null if the page doesn't hold everything needed to judge it. */
function stepTo(page, id) {
  const lines = new Map(page.lines.map((line) => [line.id, line]));
  const line = lines.get(id);
  if (!line?.follows.length || line.source === 'calculated') return null;
  const latexOf = (name) => lines.get(name)?.reading?.latex;
  const quote = (name) => ({ line: name, latex: latexOf(name) });

  // Everything further up the same work, nearest first.
  const above = [];
  const queue = [...line.follows];
  for (let next = queue.shift(); next; next = queue.shift()) {
    if (next.page || next.line === id) return null; // on another page, or in a circle
    if (above.includes(next.line)) continue;
    above.push(next.line);
    queue.push(...(lines.get(next.line)?.follows ?? []));
  }
  const first = line.follows.map((ref) => ref.line);
  const sameWork = (other) => other.follows.length === first.length && other.follows.every((ref, i) => !ref.page && ref.line === first[i]);
  const beside = page.lines.filter((other) => other.id !== id && other.source !== 'calculated' && sameWork(other)).map((other) => other.id);

  const all = [...above, ...beside, id];
  // Versions 17 and 19 will check handwriting, where a slip may only be a misread symbol.
  if (all.some((name) => !latexOf(name) || lines.get(name).source === 'handwritten')) return null;
  // If a line of its own says a=5 and this step uses a, the writer may have put the 5 in.
  // validate.mjs refuses a hint for which this is so, with the same rule from latex.mjs.
  const letters = lettersUsed([...first, id].map(latexOf));
  if (page.lines.some((other) => !other.follows.length && !all.includes(other.id) && valuesIn(other, letters).length > 0)) return null;

  const earlier = above.filter((name) => !first.includes(name) && isStatement(latexOf(name)));
  const assuming = [...new Set(above.flatMap((name) => lines.get(name).assuming ?? []))];
  return {
    from: first.map(quote),
    ...(earlier.length && { earlier: earlier.map(quote) }),
    ...(beside.length && { beside: beside.map(quote) }),
    ...(assuming.length && { assuming }),
    to: quote(id),
  };
}

/** The values that a line gives to these letters. For f(x)= or y_{1}=, the letter is the f or the y. */
function valuesIn(line, letters) {
  if (!line.reading) {
    return [];
  }
  return definitions(line.reading.latex).filter((one) => mattersTo(one, letters));
}

/** The conditions in a line that say something about these letters. */
function conditionsIn(line, letters) {
  return conditions(line.reading.latex).filter((one) => one.letters.some((letter) => mattersTo(letter, letters)));
}

/** The step again, each time with something else from the page counted in, and the verdicts that would excuse it. */
function otherReadings(page, step) {
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  const letters = lettersUsed([...step.from, step.to].map(({ latex }) => latex));
  const others = page.lines.filter((line) => line.reading && !quotes.some((quote) => quote.line === line.id));
  const quote = (line) => ({ line: line.id, latex: line.reading.latex });
  const readings = [];
  const withConditions = (line, list) => {
    const more = list.map(({ latex }) => ({ line, latex }));
    readings.push({ step: { ...step, earlier: [...(step.earlier ?? []), ...more] }, excuses: ['holds', 'unsure'] });
  };

  // The letters as the checker tells them apart: x_{1} is not x_{2}.
  const known = new Set();
  for (const { latex } of [...step.from, step.to]) {
    for (const letter of lettersOf(latex) ?? []) {
      known.add(letter);
    }
  }

  const answers = answersOf(step);
  // x>0 and x<5 on lines of their own are both given, so they also count together.
  const given = [];
  for (const line of others) {
    // x>0 or x\ne0 rules numbers out, wherever it is written.
    const ruled = conditionsIn(line, letters).filter(({ latex }) => sharesLetter(latex, known));
    const strict = ruled.filter(({ isChoice }) => !isChoice);
    if (!leavesNothing(strict, answers)) {
      for (const condition of ruled) {
        withConditions(line.id, [condition]);
      }
      if (line.follows.length === 0) {
        given.push(...strict);
      } else if (strict.length > 1) {
        withConditions(line.id, strict);
      }
    }
    // a=5, worked out somewhere else, may have been put in.
    if (!isBelow(page, line, step.to.line)) {
      for (const { latex } of valuesIn(line, letters)) {
        readings.push({ step: { ...step, from: [...step.from, { line: line.id, latex }] }, excuses: ['holds'] });
      }
    }
  }
  if (given.length > 1) {
    withConditions('several', given);
  }

  // x=1 and x=-1 under x=0 are the other answers.
  const inStep = lettersOf(step.to.latex);
  const below = others.filter((line) => isStatement(line.reading.latex) && isBelow(page, line, step.to.line)).map(quote).filter(({ latex }) => {
    const found = lettersOf(latex);
    return found?.size && [...found].every((letter) => inStep?.has(letter));
  });
  if (below.length) readings.push({ step: { ...step, beside: [...(step.beside ?? []), ...below] }, excuses: ['holds', 'unsure'] });
  return readings;
}

/** Whether x^2=x+1 or a+b=5, written somewhere else on the page, was put in. */
function usesOtherLine(page, step) {
  const read = (latex) => attempt(() => readLine(latex));
  const work = { from: step.from.map(({ latex }) => read(latex)), to: read(step.to.latex) };
  const inStep = [...step.from, step.to].map(({ line }) => line);
  for (const line of page.lines) {
    if (!line.reading || inStep.includes(line.id) || !isStatement(line.reading.latex) || isBelow(page, line, step.to.line)) {
      continue;
    }
    const equation = read(line.reading.latex);
    if (equation.relations && usesEquation(work, equation)) {
      return true;
    }
  }
  return false;
}

/** Every answer of the line before, if it is an equation with one letter that can be solved. Otherwise an empty list. */
function answersOf({ from }) {
  const lines = from.map(({ latex }) => attempt(() => readLine(latex)));
  if (lines.length > 1 || lines[0].letters?.size !== 1 || !isEquation(lines[0])) {
    return [];
  }
  const { found, complete } = attempt(() => solutions(lines, orderOf(lines)));
  if (!complete) {
    return [];
  }
  return found.map(({ known }) => known);
}

/** Whether the conditions in a line rule out every answer, as x>0 does beside x+7=3. Then they belong to another problem. */
function leavesNothing(list, answers) {
  if (answers.length === 0) {
    return false;
  }
  const lines = list.map(({ latex }) => attempt(() => readLine(latex))).filter(({ relations }) => relations);
  return answers.every((known) => lines.some((line) => attempt(() => workOut(line, known))?.true === false));
}

/** Whether a condition is about one of these letters. If it can't be read, it may be. */
function sharesLetter(latex, known) {
  const letters = lettersOf(latex);
  return letters === null || [...letters].some((letter) => known.has(letter));
}

/** The letters in a line, or null if it can't be read. */
const lettersOf = (latex) => attempt(() => readLine(latex)).letters ?? null;

/** Whether a line comes from this one, directly or through others. */
function isBelow(page, line, id, seen = new Set()) {
  if (seen.has(line?.id)) return false;
  seen.add(line?.id);
  return Boolean(line?.follows.some((ref) => ref.line === id || isBelow(page, page.lines.find((other) => other.id === ref.line), id, seen)));
}
