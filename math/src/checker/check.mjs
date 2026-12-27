// Decides whether one line of work follows from the lines before it.
//
// A step is a slip only when exact numbers prove it: numbers that make every line before it
// true and the new line false. Anything short of that is `unsure`, and the writer sees nothing.
import { definedName, isStatement, tokens } from '../../../formats/latex.mjs';
import { attempt } from '../attempt.mjs';
import { signOf } from '../decimal.mjs';
import { lettersIn } from '../read.mjs';
import * as v from '../value.mjs';
import { write } from '../write.mjs';
import { explain } from './explain.mjs';
import { bare, readLine } from './line.mjs';
import { toNumber, valueOf, workOut } from './numbers.mjs';
import { cannotJudge, isRounding, lettersOfAll, looksDeliberate, mustBePositive, usesDecimals } from './quiet.mjs';
import { rootsOf, solve } from './solve.mjs';

export const checker = { name: 'nibla-steps', version: '1' };
const nothing = new Map();

/**
 * Checks a step in the shared format. Gives { verdict } or, for a slip, { verdict, hint }.
 * `newId` makes the hint's id. Pass one where there is no crypto.randomUUID, as in an iPad's JavaScript.
 */
export function check(step, { newId = () => globalThis.crypto.randomUUID() } = {}) {
  const result = attempt(() => decide(step));
  if (!('verdict' in result)) return { verdict: 'unsure' };
  if (result.verdict !== 'slip') return { verdict: result.verdict };
  const isRight = (other) => attempt(() => decide(other)).verdict === 'holds';
  const follows = (latex) => isRight({ ...step, to: { ...step.to, latex } });
  // Whether the new line would be right if the line before it were this one.
  follows.from = (latex) => isRight({ ...step, from: [{ ...step.from[0], latex }] });
  const { reason, parts, fix } = explain(result, step, follows);
  const hint = { id: newId(), step, reason, parts, proof: result.proof, ...(fix && { fix }), checker };
  return { verdict: 'slip', hint };
}

function decide(step) {
  const work = {
    from: step.from.map(({ latex }) => readLine(latex)),
    earlier: (step.earlier ?? []).map(({ latex }) => readLine(latex)),
    beside: (step.beside ?? []).map(({ latex }) => readLine(latex)),
    assuming: (step.assuming ?? []).map(readLine),
    to: readLine(step.to.latex),
  };
  if (cannotJudge(work)) return { verdict: 'unsure' };
  const general = solutions(work.from, orderOf(work.from));
  if (followsFor(work, general)) return { verdict: 'holds' };
  if (looksDeliberate(work)) return { verdict: 'unsure' };
  const proof = disprove(work);
  return proof ? { verdict: 'slip', proof, work, general } : { verdict: 'unsure' };
}

const orderOf = (lines, first) => [...new Set([...(first ? [first] : []), ...lettersOfAll(lines)])];

/** The pairs of sides each way of making the lines true sets equal. x=3\lor x=-2 has two ways. */
function waysOf(lines) {
  let ways = [[]];
  for (const line of lines) {
    const pairs = line.relations.map(({ sides, signs }) => signs.flatMap((sign, i) => (sign === '=' && sides[i] ? [[sides[i], sides[i + 1]]] : [])));
    const choices = line.every ? [pairs.flat()] : pairs;
    ways = ways.flatMap((way) => choices.map((choice) => [...way, ...choice]));
  }
  return ways.slice(0, 16);
}

function solutions(lines, order, numbers) {
  const answers = waysOf(lines).map((way) => solve(way, order, numbers));
  return { found: answers.flatMap(({ found }) => found), complete: answers.every(({ complete }) => complete) };
}

/** What a line that starts with = carries on from. The line before it may do that too, and is taken as true. */
const borrowedFrom = (line, known) => valueOf(line.relations.at(-1).sides.at(-1), known);
const startOf = (line, known) => (line.continued ? valueOf(line.relations[0].sides[1], known) : null);

// ---- Proving a step right ----

function followsFor({ from, to }, { found, complete }) {
  if (from.every((line) => line.bare || line.continued || isEquationLine(line)) && complete && found.length) {
    const right = found.filter(({ known, free }) => free.length || from.every((line) => workOut(line, known, startOf(line, known))?.true));
    if (right.length && right.every(({ known }) => isAlwaysTrue(to, known, borrowedFrom(from[0], known)))) return true;
  }
  return from.length === 1 && isSameRelation(from[0], to);
}
const isEquationLine = (line) => line.relations.every(({ signs }) => signs.every((sign) => sign === '='));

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
    const [x, y] = sides.map((side) => side && valueOf(side, nothing));
    return x && y ? v.subtract(x, y) : null;
  });
  if (!gapA || !gapB || v.isZero(gapA) || v.isZero(gapB)) return false;
  const times = v.asRational(v.divide(gapB, gapA, () => {}));
  return times !== null && second.signs[0] === (times.n > 0n ? first.signs[0] : turned[first.signs[0]]);
}

// ---- Proving a step wrong ----

// What to try for letters that can be anything. A slip must also show up for the big numbers,
// because |x-3|=x-3 is fine for a writer who knows that x is over 3.
const tries = [
  [2, 3, 5, 7, 11, 13],
  [3, 5, 2, 11, 7, 4],
  [5, 2, 7, 3, 13, 11],
  [7, 11, 3, 2, 5, 9],
  [11, 4, 13, 5, 2, 3],
  [101, 83, 127, 71, 97, 113],
  [89, 131, 73, 103, 79, 109],
  [137, 107, 149, 139, 151, 163],
];
const firstBig = 5;

function disprove(work) {
  const { from, earlier, to } = work;
  const given = [...from, ...earlier];
  const letters = orderOf(given);
  const context = { ...work, letters, positive: letters.length > 1 ? mustBePositive([...given, to]) : null, decimals: usesDecimals([...given, to]) };
  // I may be the identity matrix, which behaves like 1.
  const identity = letters.includes('I') && letters.filter((name) => /^[A-Z]/.test(name)).length > 1;
  const targets = letters.filter((name) => !(identity && name === 'I'));
  const numbersFor = (order, row) => new Map(order.map((name, i) => [name, v.fromNumber(identity && name === 'I' ? 1 : row[i % row.length])]));

  if (given.some((line) => !line.bare && !isEquationLine(line)) && !waysOf(given).some((way) => way.length)) return byTrying(context, numbersFor);

  let proof = null;
  const free = new Set();
  // A step may be right for one letter and wrong for another. From ax=a^2b, x=ab only
  // fails for a=0, which the writer surely ruled out. So it must fail whichever letter we solve for.
  for (const target of targets.length ? targets : [undefined]) {
    const order = orderOf(given, target);
    let [tried, failed, triedBig, failedBig] = [false, null, false, false];
    for (const [i, row] of tries.entries()) {
      const { found } = solutions(given, order, numbersFor(order, row));
      const answers = found.map(({ known }) => tryOut(context, known)).filter(Boolean);
      const wrong = answers.find(({ slip }) => slip)?.slip;
      tried ||= answers.length > 0;
      failed ??= wrong ?? null;
      if (i >= firstBig) {
        triedBig ||= answers.length > 0;
        failedBig ||= Boolean(wrong);
      }
      for (const solution of found) for (const letter of solution.free) free.add(letter);
      if (found.every((solution) => !solution.free.length)) {
        triedBig = false; // nothing was chosen, so other numbers would change nothing
        break;
      }
    }
    if (!tried) continue;
    if (!failed || (triedBig && !failedBig)) return null;
    proof ??= failed;
  }
  return proof && !losesFreeLetter(work, free) ? proof : null;
}

/** x+y=5, then x=2, picks a number for a letter that could be anything. */
function losesFreeLetter({ from, to }, free) {
  const named = to.continued ? from[0].name : null;
  const mustStay = [...free].filter((letter) => letter !== named && from.some((line) => line.letters.has(letter)));
  return to.relations.some((relation) => {
    const letters = lettersOfRelation(relation);
    return mustStay.some((letter) => !letters.has(letter));
  });
}
const lettersOfRelation = ({ sides }) => new Set(sides.flatMap((side) => [...lettersIn(side)]));

/** Inequalities: tries numbers on both sides of every place where something changes. */
function byTrying(context, numbersFor) {
  const { from, earlier, to, letters } = context;
  if (losesFreeLetter(context, new Set(letters))) return null;
  if (letters.length !== 1) {
    // With several letters, a writer may know that they are all above zero.
    const everyLetter = { ...context, positive: new Set(letters) };
    for (const row of tries) {
      const slip = tryOut(everyLetter, numbersFor(letters, row))?.slip;
      if (slip) return slip;
    }
    return null;
  }
  const [letter] = letters;
  const whole = [...Array(31).keys()].flatMap((n) => (n ? [n, -n] : [0]));
  const edges = [...from, ...earlier, to].flatMap(({ relations }) =>
    relations.flatMap(({ sides }) =>
      sides.slice(1).flatMap((side, i) => {
        const [a, b] = [valueOf(sides[i], nothing), valueOf(side, nothing)];
        return a && b ? rootsOf(v.subtract(a, b).top, letter).roots.filter(v.asRational) : [];
      }),
    ),
  );
  const tenth = v.divide(v.fromNumber(1), v.fromNumber(10), () => {});
  const near = edges.flatMap((edge) => [1, -1].flatMap((side) => [v.fromNumber(side), v.multiply(v.fromNumber(side), tenth)]).map((gap) => v.add(edge, gap)));
  for (const value of [...[...whole, 100, -100, 1000, -1000].map(v.fromNumber), ...near, ...edges]) {
    const slip = tryOut(context, new Map([[letter, value]]))?.slip;
    if (slip) return slip;
  }
  return null;
}

/** Works out every line. Null if these numbers don't count, {} if the step is fine for them, or { slip } with the proof. */
function tryOut(context, point) {
  const { from, earlier, beside, assuming, to, letters, positive, decimals } = context;
  if ([...point.values()].some(v.hasLetters) || letters.some((letter) => !point.has(letter))) return null;
  if (positive && letters.some((letter) => v.isZero(point.get(letter)) || (positive.has(letter) && signOf(point.get(letter)) < 0))) return null;
  const before = from.map((line) => workOut(line, point, startOf(line, point)));
  const above = earlier.map((line) => workOut(line, point));
  if ([...before, ...above, ...assuming.map((line) => workOut(line, point))].some((worked) => !worked?.true)) return null;
  const borrowed = before[0].last;
  const after = workOut(to, point, borrowed);
  if (!after) return null;
  if (after.true) return {};
  const others = beside.map((line) => workOut(line, point, borrowed));
  // Another line may cover these numbers, or may be one we can't work out.
  if (others.some((worked) => !worked || worked.true)) return {};
  if (isClose(to, after, point, borrowedTree(from[0]), decimals)) return {};
  const written = (lines) => lines.map(({ sides }) => sides.map((side) => side.map(write)));
  return {
    slip: {
      values: Object.fromEntries(letters.map((letter) => [letter, write(point.get(letter))])),
      from: written(before),
      ...(above.length && { earlier: written(above) }),
      ...(others.length && { beside: written(others) }),
      to: written([after])[0],
    },
  };
}
const borrowedTree = (line) => line.relations.at(-1).sides.at(-1);

/** Whether the new line only misses because of rounding. */
function isClose(line, { sides }, point, before, decimals) {
  return line.relations.some((relation, i) => {
    const trees = relation.sides.map((side) => side ?? before);
    return relation.signs.every((sign, j) => {
      const [a, b] = [sides[i][j], sides[i][j + 1]];
      if (v.equal(a, b)) return true;
      const pair = [trees[j], trees[j + 1]];
      return isRounding(pair, [toNumber(a), toNumber(b)], pair.map((tree) => sizeOf(tree, point)), decimals);
    });
  });
}

/** How big the numbers inside a side get. 100-99 has size 199, not 1. */
function sizeOf(tree, point) {
  const node = bare(tree);
  const inner = (part) => sizeOf(part, point);
  if (node.type === 'negate') return inner(node.inside);
  if (node.type === 'add' || node.type === 'subtract') return inner(node.left) + inner(node.right);
  if (node.type === 'multiply') return inner(node.left) * inner(node.right);
  const value = valueOf(node, point);
  return value ? Math.abs(toNumber(value)) : NaN;
}

// ---- Finding the step on a page ----

/** Checks one line of a page in the shared format against the lines it follows. */
export function checkLine(page, id, options) {
  const step = stepTo(page, id);
  return step ? check(step, options) : { verdict: 'unsure' };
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
  const earlier = above.filter((name) => !first.includes(name) && isStatement(latexOf(name)));
  const assuming = [...new Set(above.flatMap((name) => lines.get(name).assuming ?? []))];

  // If the page says a=5 somewhere and this step uses a, the writer may have put the 5 in.
  const used = new Set([...first, id].flatMap((name) => tokens(latexOf(name))));
  const definesOne = (other) => {
    const name = !other.follows.length && other.reading && !all.includes(other.id) && definedName(other.reading.latex);
    return name && (used.has(name) || tokens(name).length > 1);
  };
  if (page.lines.some(definesOne)) return null;
  return {
    from: first.map(quote),
    ...(earlier.length && { earlier: earlier.map(quote) }),
    ...(beside.length && { beside: beside.map(quote) }),
    ...(assuming.length && { assuming }),
    to: quote(id),
  };
}
