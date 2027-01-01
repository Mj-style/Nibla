// Finds the step that ends at one line of a page, and checks it.
import { conditions, definition, equationsIn, isContinued, isStatement, lettersUsed, mattersTo, tokens } from '../../../formats/latex.mjs';
import { attempt, isOutOfSteps } from '../attempt.mjs';
import { spend } from '../rational.mjs';
import { check, idMaker } from './check.mjs';
import { areAnswers, missingAnswers, ruleOutAll } from './conditions.mjs';
import { readLine } from './line.mjs';

const unsure = { verdict: 'unsure' };
// All the other readings of a page share this much work, which is about a second. A page can have many lines
// that need one, and with a limit for each they would add up. All the conditions on a page share as much again.
const mostSteps = 250000;
// One reading may not spend all of it on explaining. No step in our test sets needs more than 60000.
const mostToExplain = 100000;
// For each symbol in a line that may hold a condition.
const stepsToRead = 10;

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
  if (mayBeExcused(page, step, options) || mayBeRuledOut(page, step)) {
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

/** Whether the step only leaves out answers that conditions elsewhere on the page rule out, or might. */
function mayBeRuledOut(page, step) {
  const ruledOut = attempt(() => {
    // If the answers take too much work to find, the step keeps its verdict.
    const missing = attempt(() => missingAnswers(step));
    if (missing === null || missing.problem) {
      return false;
    }
    return ruleOutAll(missing, conditionsBeside(page, step));
  }, mostSteps);
  // As above, too much work gives a problem instead of an answer.
  return ruledOut !== false;
}

/**
 * What `conditions` gives for each line that isn't part of the step. A list such as x\in\{2,3\} is left out if it
 * may be the answers of another problem: if it follows an equation, or if all its numbers fit one on the page.
 */
function* conditionsBeside(page, step) {
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  const isInStep = (line) => quotes.some((quote) => quote.line === line.id);
  const below = linesBelow(page, step.to.line);
  const lines = new Map(page.lines.map((line) => [line.id, line]));
  // The equations in each line, by its id. Most pages have no such list, so this waits for one.
  const known = new Map();
  const equationsOf = (line) => {
    if (!known.has(line.id)) {
      const { latex } = line.reading;
      spend(latex.length * stepsToRead);
      known.set(line.id, equationsIn(latex));
    }
    return known.get(line.id);
  };
  for (const line of page.lines) {
    if (!line.reading || isInStep(line)) {
      continue;
    }
    const found = conditions(line.reading.latex);
    if (found === null) {
      continue;
    }
    // Reading is work too.
    spend(line.reading.latex.length * stepsToRead);
    // What follows from a step can't explain it.
    if (below.has(line.id)) {
      continue;
    }
    if (!found.some(({ isList }) => isList)) {
      yield found;
      continue;
    }
    const others = found.filter(({ isList }) => !isList);
    if (!followsEquation(lines, line, equationsOf)) {
      const equations = page.lines.filter((other) => other.reading && !isInStep(other)).flatMap(equationsOf);
      others.push(...found.filter((part) => part.isList && !areAnswers(part, equations)));
    }
    yield others;
  }
}

/** Whether a line further up the same work has an equation, or is on another page, where we can't see it. */
function followsEquation(lines, line, equationsOf) {
  const seen = new Set();
  const queue = [...line.follows];
  while (queue.length > 0) {
    const next = queue.pop();
    if (next.page) {
      return true;
    }
    if (seen.has(next.line)) {
      continue;
    }
    seen.add(next.line);
    const above = lines.get(next.line);
    if (above?.reading && equationsOf(above).length > 0) {
      return true;
    }
    queue.push(...(above?.follows ?? []));
  }
  return false;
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
  if (page.lines.some((other) => !other.follows.length && !all.includes(other.id) && defines(other, letters))) return null;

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

/** Whether a line says what one of these letters is. For f(x)= or y_{1}=, that is the f or the y. */
function defines(line, letters) {
  if (!line.reading) {
    return false;
  }
  const defined = definition(line.reading.latex);
  return defined !== null && mattersTo(defined, letters);
}

/** The step again, each time with something else from the page counted in, and the verdicts that would excuse it. */
function otherReadings(page, step) {
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  const letters = lettersUsed([...step.from, step.to].map(({ latex }) => latex));
  const others = page.lines.filter((line) => line.reading && isStatement(line.reading.latex) && !quotes.some((quote) => quote.line === line.id));
  const quote = (line) => ({ line: line.id, latex: line.reading.latex });
  const readings = [];

  for (const line of others) {
    const { latex } = line.reading;
    // x>0 or x\ne0 rules numbers out, wherever it is written.
    if (/^(?:[a-zA-Z]|\\[a-z]+)\s*(?:<|>|\\[lgn]eq?(?![a-zA-Z]))/.test(latex)) {
      if (!mattersTo({ letter: tokens(latex)[0], isPlain: true }, letters)) {
        continue;
      }
      readings.push({ step: { ...step, earlier: [...(step.earlier ?? []), quote(line)] }, excuses: ['holds', 'unsure'] });
    } else if (defines(line, letters) && !isBelow(page, line, step.to.line)) {
      // a=5, worked out somewhere else, may have been put in.
      readings.push({ step: { ...step, from: [...step.from, quote(line)] }, excuses: ['holds'] });
    }
  }

  // x=1 and x=-1 under x=0 are the other answers.
  const inStep = lettersOf(step.to.latex);
  const below = others.filter((line) => isBelow(page, line, step.to.line)).map(quote).filter(({ latex }) => {
    const found = lettersOf(latex);
    return found?.size && [...found].every((letter) => inStep?.has(letter));
  });
  if (below.length) readings.push({ step: { ...step, beside: [...(step.beside ?? []), ...below] }, excuses: ['holds', 'unsure'] });
  return readings;
}

/** The letters in a line, or null if it can't be read. */
const lettersOf = (latex) => attempt(() => readLine(latex)).letters ?? null;

/** Whether a line comes from this one, directly or through others. */
function isBelow(page, line, id, seen = new Set()) {
  if (seen.has(line?.id)) return false;
  seen.add(line?.id);
  return Boolean(line?.follows.some((ref) => ref.line === id || isBelow(page, page.lines.find((other) => other.id === ref.line), id, seen)));
}

/** The ids of all lines that `isBelow` is true for, found in one go. */
function linesBelow(page, id) {
  const next = new Map();
  for (const line of page.lines) {
    for (const ref of line.follows) {
      if (!next.has(ref.line)) {
        next.set(ref.line, []);
      }
      next.get(ref.line).push(line.id);
    }
  }
  const below = new Set();
  const queue = [id];
  while (queue.length > 0) {
    for (const line of next.get(queue.pop()) ?? []) {
      if (!below.has(line)) {
        below.add(line);
        queue.push(line);
      }
    }
  }
  return below;
}
