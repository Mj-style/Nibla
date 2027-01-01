// Finds the step that ends at one line of a page, and checks it.
import { conditions, definitions, isContinued, isStatement, lettersUsed, mattersTo, tokens } from '../../../formats/latex.mjs';
import { attempt, isOutOfSteps } from '../attempt.mjs';
import { check, idMaker } from './check.mjs';
import { excusedByConditions } from './conditions.mjs';
import { readLine } from './line.mjs';

const unsure = { verdict: 'unsure' };
// All the readings that count another line in share this much work, which is about a second. A page can have many
// lines that need one, and with a limit for each they would add up. All the conditions on a page share as much
// again, so nothing on a page can take more than twice this.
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
  if (mayBeExcused(page, step, options) || mayBeExplained(page, step)) {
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

/** Whether a condition somewhere on the page explains the step, or might. */
function mayBeExplained(page, step) {
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  const found = [];
  for (const line of page.lines) {
    if (!line.reading || quotes.some((quote) => quote.line === line.id)) {
      continue;
    }
    const inLine = conditions(line.reading.latex);
    // What follows from a step can't explain it.
    if (inLine !== null && !isBelow(page, line, step.to.line)) {
      found.push(inLine);
    }
  }
  if (found.length === 0) {
    return false;
  }
  const letters = lettersUsed([...step.from, step.to].map(({ latex }) => latex));
  // As above, too much work gives a problem instead of an answer.
  return attempt(() => excusedByConditions(step, found, letters), mostSteps) !== false;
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
  if (page.lines.some((other) => !other.follows.length && !all.includes(other.id) && valuesIn(other, letters).some(({ isWorkedOut }) => !isWorkedOut))) return null;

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

/** The values that a line gives to these letters. For f(x)= or y_{1}=, that is the f or the y. */
function valuesIn(line, letters) {
  if (!line.reading) {
    return [];
  }
  return definitions(line.reading.latex).filter((defined) => mattersTo(defined, letters));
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
    // x>0 or x\ne0 rules numbers out, wherever it is written. This wide rule, older than conditions.mjs, also
    // excuses any answer that meets the condition. It stays for these plain forms, so that nothing gets a new mark.
    if (/^(?:[a-zA-Z]|\\[a-z]+)\s*(?:<|>|\\[lgn]eq?(?![a-zA-Z]))/.test(latex)) {
      if (!mattersTo({ letter: tokens(latex)[0], isPlain: true }, letters)) {
        continue;
      }
      readings.push({ step: { ...step, earlier: [...(step.earlier ?? []), quote(line)] }, excuses: ['holds', 'unsure'] });
    } else if (!isBelow(page, line, step.to.line)) {
      // a=5, worked out somewhere else, may have been put in.
      const values = valuesIn(line, letters).map(({ latex: value }) => ({ line: line.id, latex: value }));
      for (const value of values) {
        readings.push({ step: { ...step, from: [...step.from, value] }, excuses: ['holds'] });
      }
      // From x=3,\ y=2 both may have been put in.
      if (values.length > 1) {
        readings.push({ step: { ...step, from: [...step.from, ...values] }, excuses: ['holds'] });
      }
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
