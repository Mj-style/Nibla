// Decides whether one line of work follows from the lines before it.
//
// A step is a slip only when exact numbers prove it: numbers that make every line before it
// true and the new line false. Anything short of that is `unsure`, and the writer sees nothing.
import { attempt } from '../attempt.mjs';
import * as v from '../value.mjs';
import { explain } from './explain.mjs';
import { isEquation, lastSide, readLine } from './line.mjs';
import { valueOf, workOut } from './numbers.mjs';
import { orderOf, pointsFor, solutions, startOf } from './points.mjs';
import { cannotJudge, looksDeliberate, looksNew, rightSomewhere } from './quiet.mjs';

export { checkLine } from './page.mjs';
export const checker = { name: 'nibla-steps', version: '1' };

/** Thrown when a hint could never get an id. The app is set up wrongly, and must pass `newId`. */
export class MissingIdError extends Error {
  constructor() {
    super('The step checker needs a way to make ids. There is no crypto.randomUUID here, so pass a function as newId.');
    this.name = 'MissingIdError';
  }
}

/** Thrown when `newId` gives something that can't be an id. The hint would not be a valid one. */
export class InvalidIdError extends Error {
  constructor(id) {
    let given = `a value of type ${typeof id}`;
    if (id === '') {
      given = 'an empty text';
    } else if (typeof id?.then === 'function') {
      given = 'a promise';
    }
    super(`newId must give an id as text, at once. It gave ${given}.`);
    this.name = 'InvalidIdError';
  }
}

/** The function that makes a hint's id: the caller's own, or else the random one that comes with JavaScript. */
export function idMaker({ newId } = {}) {
  if (typeof newId === 'function') {
    return newId;
  }
  if (newId === undefined && typeof globalThis.crypto?.randomUUID === 'function') {
    return () => globalThis.crypto.randomUUID();
  }
  throw new MissingIdError();
}

/**
 * Checks a step in the shared format. Gives { verdict } or, for a slip, { verdict, hint }.
 *
 * `newId` makes the hint's id. Pass one where there is no crypto.randomUUID, as in an iPad's JavaScript.
 * Without either, this throws a MissingIdError at once, whatever the step is. Otherwise every slip
 * would quietly turn into `unsure`, and nobody would notice.
 *
 * A bug in here must never stop the writer, so an unexpected error gives `unsure` and goes to `onError`.
 * If `newId` gives anything but a text with something in it, this throws an InvalidIdError.
 * An error thrown by `newId` or `onError` is the caller's own, so it goes back to the caller.
 *
 * `explainSteps` limits the work spent on saying what went wrong.
 */
export function check(step, options = {}) {
  const newId = idMaker(options);
  const { onError = () => {}, explainSteps } = options;
  let answer;
  try {
    answer = judge(step, explainSteps);
  } catch (error) {
    onError(error);
    return { verdict: 'unsure' };
  }
  if (answer.verdict !== 'slip') {
    return answer;
  }
  const id = newId();
  if (typeof id !== 'string' || id === '') {
    throw new InvalidIdError(id);
  }
  return { verdict: 'slip', hint: { id, ...answer.hint } };
}

/** The same answer as `check` gives, but a hint has no id yet. */
function judge(step, explainSteps) {
  const decision = attempt(() => decide(step));
  if (decision.verdict !== 'slip') {
    // A line that can't be read, or too much work, gives a problem and no verdict.
    return { verdict: decision.verdict ?? 'unsure' };
  }
  const holds = (other) => attempt(() => decide(other, true), 40000).verdict === 'holds';
  const tests = {
    newLineWorks: (latex) => holds({ ...step, to: { ...step.to, latex } }),
    oldLineWorks: (latex) => holds({ ...step, from: [{ ...step.from[0], latex }] }),
  };
  const cause = explain(decision, step, tests, explainSteps);
  if (looksNew(decision.work, cause)) {
    return { verdict: 'unsure' };
  }
  const hint = { step, reason: cause.reason };
  if (cause.size) {
    hint.size = cause.size;
  }
  hint.parts = cause.parts;
  hint.proof = decision.proof;
  if (cause.fix) {
    hint.fix = cause.fix;
  }
  hint.checker = checker;
  return { verdict: 'slip', hint };
}

function decide(step, onlyProveRight = false) {
  const readAll = (quotes = []) => quotes.map(({ latex }) => readLine(latex));
  const work = {
    from: readAll(step.from),
    earlier: readAll(step.earlier),
    beside: readAll(step.beside),
    assuming: (step.assuming ?? []).map(readLine),
    to: readLine(step.to.latex),
  };
  if (cannotJudge(work)) return { verdict: 'unsure' };
  const general = solutions(work.from, orderOf(work.from));
  if (follows(work, general)) return { verdict: 'holds' };
  if (onlyProveRight || looksDeliberate(work)) return { verdict: 'unsure' };
  const tried = pointsFor(work);
  const proof = tried.points.find((point) => point.proof)?.proof;
  if (!proof || rightSomewhere(work, tried)) return { verdict: 'unsure' };
  return { verdict: 'slip', proof, work, general };
}

/** Whether every solution of the old lines fits the new one, whatever its letters are. */
function follows({ from, to }, { found, complete }) {
  if (from.every((line) => line.isExpression || isEquation(line)) && complete) {
    // Solving can suggest a number that isn't a solution, such as when both sides were squared.
    const real = found.filter(({ known, free }) => free.length || from.every((line) => workOut(line, known, startOf(line, known))?.true));
    if (real.length && real.every(({ known }) => isAlwaysTrue(to, known, valueOf(lastSide(from[0]), known)))) return true;
  }
  return from.length === 1 && isSameRelation(from[0], to);
}

function isAlwaysTrue(line, known, borrowed) {
  const truths = line.relations.map(({ sides, signs }) => {
    const values = sides.map((side) => (side ? valueOf(side, known) : borrowed));
    return !values.includes(null) && signs.every((sign, i) => sign === '=' && v.equal(values[i], values[i + 1]));
  });
  return line.every ? truths.every(Boolean) : truths.some(Boolean);
}

const turned = { '=': '=', '<': '>', '>': '<', '<=': '>=', '>=': '<=' };
/** -2x<6 and x>-3 are the same, because one is the other times a number. */
function isSameRelation(a, b) {
  const [first, second] = [a, b].map(({ relations }) => (relations.length === 1 && relations[0].signs.length === 1 ? relations[0] : null));
  if (!first || !second) return false;
  const [gapA, gapB] = [first, second].map(({ sides }) => {
    const [x, y] = sides.map((side) => side && valueOf(side));
    return x && y ? v.subtract(x, y) : null;
  });
  if (!gapA || !gapB || v.isZero(gapA) || v.isZero(gapB)) return false;
  const times = v.asRational(v.divide(gapB, gapA, () => {}));
  return times !== null && second.signs[0] === (times.n > 0n ? first.signs[0] : turned[first.signs[0]]);
}
