// Says what went wrong in a step that is already proven wrong.
//
// It mends the new line in the ways people usually slip, such as turning one sign around. When
// a mended line follows, that was the slip.
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { attempt, isOutOfSteps } from '../attempt.mjs';
import { lettersIn } from '../read.mjs';
import { write } from '../write.mjs';
import { allNodes, isInequality, lastSide, lettersOfAll, nodes, readLine, sidesOf, termsOf, withoutBrackets } from './line.mjs';
import { valueOf, workOut } from './numbers.mjs';
import { solutions } from './points.mjs';
import { rootsOf, solve } from './solve.mjs';

const mostTries = 16;
const longestFix = 80;
// The limit for one whole explanation, however many lines it tries. It is as much as the verdict itself may use.
const mostSteps = 250000;

/**
 * { reason, size, parts, fix, alike }. The size is `tiny` when one sign, in either line, or one number in the
 * new line makes the step right, and `big` otherwise. An inequality is `big` if it also points the wrong way.
 * Without a clear cause, the reason is `other` and nothing is pointed at. `alike` is false if the new line has nothing in common with what it should be.
 * `newLineWorks` and `oldLineWorks` tell whether the step would be right with another line there.
 *
 * All of it together may take `steps`. If they run out, the step is still wrong, but less is said about it:
 * `size` is left out unless a small fix was already found, because `big` would claim that there is none. The reason is
 * `other` if there were signs left to try.
 */
export function explain(decision, step, tests, steps = mostSteps) {
  const cause = attempt(() => findCause(decision, step, tests), steps);
  // It gave up at a place that has no answer of its own. That says nothing about the slip.
  if (cause.problem) {
    return { reason: 'other', parts: [], alike: false };
  }
  return cause;
}

function findCause({ work, general }, step, { newLineWorks, oldLineWorks }) {
  const { from, to } = work;
  const inNew = ({ at }) => ({ line: step.to.line, at });
  const inOld = ({ at }) => ({ line: step.from[0].line, at });
  let left = mostTries;
  const works = (test, latex) => Boolean(latex) && left-- > 0 && !isOutOfSteps() && test(latex);

  // This comes first, because whether the lines are alike can decide if the step is marked at all.
  // So trying signs must not use up the steps for it.
  const compared = attempt(() => compare(work, general)) ?? {};

  const turned = turnedAround(to);
  if (turned && works(newLineWorks, turned.latex)) return { reason: 'inequality-direction', size: 'tiny', parts: [inNew(turned)], fix: turned.latex, alike: true };

  const mended = signInNewLine(from, to, (latex) => works(newLineWorks, latex));
  // F-mg=ma, then F+mg=ma, only looks like a slip. If nothing else changed, it is another case.
  if (mended && step.from.some(({ latex }) => sameText(latex, mended.fix))) mended.alike = false;
  if (mended) return { ...mended, size: mended.terms.length === 1 ? 'tiny' : 'big', parts: mended.terms.map(({ node }) => inNew(node)) };

  const lost = attempt(() => lostSolution(work, general));
  if (lost && !lost.problem) return { reason: 'lost-solution', size: 'big', parts: [], ...tidyFix(lost.latex, step, newLineWorks), alike: true };

  const { wrong = [], latex, oneTerm = false, sameKinds = false, alike = false } = compared;
  const fix = tidyFix(latex, step, newLineWorks);
  // If in doubt, it isn't alike, because then a step with several letters stays unmarked.
  const seemsAlike = alike && !(isOutOfSteps() && maybeOnlySignsDiffer(to, step));

  const old = from[0].every || !isPlainArithmetic([from[0]]) ? null : signInOldLine(from[0], to, (other) => works(oldLineWorks, other));
  // 3-x>5, then x>2, also points the wrong way, so one sign isn't enough there.
  if (old) {
    const size = sizeOf(!isInequality(to) || oneNumberMends(from, to, newLineWorks));
    return { reason: old.moved ? 'moved-term' : 'sign', size, parts: [inOld(old.term.node)], ...fix, alike: true };
  }

  // With signs left to try, one of them may have been the slip, so don't name another cause.
  const triedSigns = !isOutOfSteps();

  // P=2(l+w), then P=2l+w, needs a 2 where there was no number.
  const isTiny = (oneTerm && newLineWorks(latex)) || (fix.fix && differsInOneNumber(fix.fix, to.latex)) || oneNumberMends(from, to, newLineWorks);
  const expanded = to.relations.length === 1 && leftOutBrackets(from, to);
  const added = sameKinds && isPlainArithmetic([...from, to]) && (to.continued || fix.fix);
  let reason = 'other';
  if (triedSigns && expanded) {
    reason = 'expansion';
  } else if (triedSigns && added) {
    reason = 'arithmetic';
  }
  return { reason, size: sizeOf(isTiny), parts: wrong.map(inNew), ...fix, alike: seemsAlike };
}

/** `tiny` has been proven by a small fix. `big` means that none of the usual tries was enough, so without steps left for them nobody knows. */
function sizeOf(isTiny) {
  if (isTiny) {
    return 'tiny';
  }
  if (isOutOfSteps()) {
    return undefined;
  }
  return 'big';
}

const sameText = (a, b) => a.replace(/\s/g, '') === b.replace(/\s/g, '');

/** A corrected line, if it is right and worth showing. */
function tidyFix(latex, step, newLineWorks) {
  if (!latex || latex.length > longestFix) return {};
  if (step.from.some((quote) => sameText(quote.latex, latex))) return {};
  // The writer's 0.6 would come back as a fraction.
  if ([...step.from, step.to].some((quote) => quote.latex.includes('.'))) return {};
  return newLineWorks(latex) ? { fix: latex } : {};
}

/** An inequality with its sign pointing the other way. */
function turnedAround({ latex, relations }) {
  const [{ sides, signs }, ...more] = relations;
  if (more.length || signs.length !== 1 || !/[<>]/.test(signs[0]) || !sides[0]) return null;
  const other = { '<': '>', '>': '<', '\\le': '\\ge', '\\leq': '\\geq', '\\ge': '\\le', '\\geq': '\\leq' };
  const start = sides[0].at[1];
  const found = latex.slice(start, sides[1].at[0]).match(/<|>|\\[lg]eq?(?![a-zA-Z])/);
  const at = [start + found.index, start + found.index + found[0].length];
  return { latex: latex.slice(0, at[0]) + other[found[0]] + latex.slice(at[1]), at };
}

/** The terms of every sum in a side, outermost first. */
function everyTerm(side, latex) {
  const inner = new Set();
  return [...nodes(side)].flatMap((node) => {
    if (inner.has(node)) return [];
    if (node === side || /^(?:add|subtract|negate)$/.test(node.type)) {
      for (let part = node; /^(?:add|subtract)$/.test(part.type); part = part.left) inner.add(part.left);
      return termsOf(node, latex);
    }
    return [];
  });
}

/** The line with the sign in front of one term turned around, or null if that can't be written neatly. */
function flip(latex, { node, negative, operator }) {
  let turned;
  if (operator === null) turned = `${latex.slice(0, node.at[0])}-${latex.slice(node.at[0])}`;
  else if (latex.startsWith('\\pm', operator)) return null;
  else {
    const starts = /(?:^|[=<>({[|]|\\(?:le|leq|ge|geq|ne|neq|lor|\\|lvert))\s*$/.test(latex.slice(0, operator));
    turned = latex.slice(0, operator) + (negative ? (starts ? '' : '+') : '-') + latex.slice(operator + 1);
  }
  return /[+-]\s*[+-]|\\(?:cdot|div)\s*[+-]/.test(turned) ? null : turned;
}

/** Every way to turn one or two signs around in the new line, the likeliest first: { terms, fix, alike }. The fix is null if it can't be written neatly. */
function* signChanges(to) {
  // In x+3=6\lor x-2=6 the idea is wrong, not a sign.
  if (to.relations.length > 1 && to.relations.some(({ sides }) => sides[0]?.type !== 'letter')) {
    return;
  }
  const all = sidesOf(to).flatMap((side) => {
    const terms = everyTerm(side, to.latex);
    // For x=4 that should be x=-4, the sign belongs with the 4. -x=4 is right too, but nobody writes that.
    const mayAdd = (term) => term.operator !== null || to.continued || !lettersIn(term.node).size;
    return terms.filter(mayAdd).map((term) => ({ ...term, whole: terms.length === 1 }));
  });
  // Signs that were written come first, because that is where the writer went wrong.
  const terms = [...all.filter((term) => term.operator !== null), ...all.filter((term) => term.operator === null)];
  for (const term of terms) {
    yield { terms: [term], fix: flip(to.latex, term), alike: !term.whole };
  }
  // -(x-7) written as -x-7 has one sign wrong, but -(-x+7) written as -x+7 has two.
  for (const [i, first] of terms.entries()) {
    for (const second of terms.slice(i + 1)) {
      // The later one first, so that the earlier one's place doesn't change.
      const [early, late] = [first, second].sort((a, b) => a.node.at[0] - b.node.at[0]);
      const once = flip(to.latex, late);
      yield { terms: [early, late], fix: once && flip(once, early), alike: true };
    }
  }
}

/** One or two signs in the new line that make it right when turned around: { reason, terms, fix, alike }. */
function signInNewLine(from, to, works) {
  for (const change of signChanges(to)) {
    if (works(change.fix)) {
      let reason = 'sign';
      if (change.terms.length === 1 && crossed(from, to, change.terms[0])) {
        reason = 'moved-term';
      }
      return { ...change, reason };
    }
  }
  return null;
}

/**
 * Whether turning signs around could have shown that the new line is a new equation and no slip, as in F-mg=ma, then F+mg=ma.
 * It only looks at how the lines are written, for when no steps are left to try them.
 */
function maybeOnlySignsDiffer(to, step) {
  for (const { fix, alike } of signChanges(to)) {
    if (fix) {
      const isOldLine = step.from.some(({ latex }) => sameText(latex, fix));
      if (isOldLine || !alike) {
        return true;
      }
    }
  }
  return false;
}

const text = (node, latex) => latex.slice(...node.at).replace(/\s/g, '');
const equationSides = ({ relations }) => (relations.length === 1 && relations[0].sides.length === 2 && relations[0].sides[0] ? relations[0].sides : null);

/** Whether a term went to the other side of the equals sign with the sign it had. */
function crossed(from, to, term) {
  const [before, after] = [from.length === 1 && equationSides(from[0]), equationSides(to)];
  if (!before || !after) return false;
  const places = (sides, latex) => sides.map((side) => everyTerm(side, latex).filter((t) => t.negative === term.negative && text(t.node, latex) === text(term.node, to.latex)).length > 0);
  const [was, is] = [places(before, from[0].latex), places(after, to.latex)];
  if (was[0] === was[1] || is[0] === is[1]) return false;
  // In y=mx+b, then x=(y+b)/m, the b stayed on the right but the x went left.
  const across = to.name ? before.findIndex((side) => [...nodes(side)].some((node) => node.name === to.name)) !== 0 : false;
  return (was[0] !== is[0]) !== across;
}

/**
 * 3x-15=8, then 3x=-7: the 15 moved with its old sign and was added up in the same step.
 * Or 2x-5x, then =7x: the 5x lost its sign. Either way, the new line is right for an old
 * line with one sign turned around. Gives that term, and whether it moved.
 */
function signInOldLine(before, to, works) {
  const [sides, after] = [equationSides(before), equationSides(to)];
  // Nobody misreads the sign of a y that stands alone.
  for (const side of sidesOf(before).filter((tree) => tree.type !== 'letter')) {
    for (const term of everyTerm(side, before.latex)) {
      const other = flip(before.latex, term);
      if (!works(other)) continue;
      if (!sides || !after) return { term, moved: false };
      const i = sides.indexOf(side);
      const stayed = termsOf(after[i], to.latex).some((t) => text(t.node, to.latex) === text(term.node, before.latex));
      const otherSideChanged = text(sides[1 - i], before.latex) !== text(after[1 - i], to.latex);
      return { term, moved: !stayed && otherSideChanged };
    }
  }
  return null;
}

/** x^2=25, then x=5: some solutions are still there, and none are new. */
function lostSolution({ from, earlier, to }, { found, complete }) {
  const letters = [...to.letters];
  if (letters.length !== 1 || !complete || found.some(({ free }) => free.length) || to.every || to.continued) return null;
  const all = found.map(({ known }) => known).filter((known) => [...from, ...earlier].every((line) => workOut(line, known)?.true));
  const kept = all.filter((known) => workOut(to, known)?.true);
  if (!kept.length || kept.length === all.length) return null;
  const pairs = to.relations.map(({ sides }) => solve(sides.slice(1).map((side, i) => [sides[i], side]), letters));
  const has = (list, known) => list.some((other) => v.equal(other.get(letters[0]), known.get(letters[0])));
  if (pairs.some((answer) => !answer.complete || answer.found.some(({ known }) => !has(all, known)))) return null;
  const alone = to.relations.every(({ sides }) => sides.length === 2 && sides[0].name === letters[0]);
  return { latex: alone ? all.map((known) => `${letters[0]}=${write(known.get(letters[0]))}`).join('\\lor ') : null };
}

/** Compares the new line with what it should have come to: { wrong, latex, oneTerm, sameKinds, alike }. */
function compare({ from, to }, { found }) {
  if (from.length > 1 && !to.continued) return null;
  if (to.relations.length !== 1 || found.length !== 1) return null;
  const { known } = found[0];
  const { sides } = to.relations[0];
  if (to.continued) {
    const should = valueOf(lastSide(from[0]), known);
    const values = sides.slice(1).map((side) => valueOf(side, known));
    const first = values.findIndex((value) => !value || !should || !v.equal(value, should));
    return first < 0 || !should || !values[first] ? null : mismatch(sides[first + 1], should, to.latex, known);
  }
  // 2(n+1)=-12, then 2n+1=-12: one side is right, so the other must equal the side it came from.
  const before = equationSides(from[0]);
  const after = equationSides(to);
  if (!before || !after) return null;
  const values = [...before, ...after].map((side) => valueOf(side));
  if (values.includes(null)) return null;
  const [a, b, x, y] = values;
  if (v.equal(b, y) && !v.equal(a, x)) return mismatch(after[0], a, to.latex, new Map(), before[0]);
  if (v.equal(a, x) && !v.equal(b, y)) return mismatch(after[1], b, to.latex, new Map(), before[1]);
  return null;
}

// ---- Whether one number is all that is wrong ----

const mostNumbers = 8;
const wanted = '\\bigstar';

/** x+3=10, then x=8. Works out what each number in the new line should have been, and tries it. */
function oneNumberMends(from, to, newLineWorks) {
  return Boolean(attempt(() => {
    const numbers = allNodes(to).filter(({ type }) => type === 'number');
    if (numbers.length > mostNumbers) return false;
    // In x=1\lor x=3, for x^2-5x+6=0, only the solution x=2 shows what the 1 should be.
    const ways = [[7, 11, 5, 13], [2, 3, 7, 5], [3, 5, 2, 11]].map((row) => waysToBeTrue(from, row));
    const powers = new Set(allNodes(to).flatMap(({ type, exponent }) => (type === 'power' ? [...nodes(exponent)] : [])));
    const works = (latex) => isTrueAt(ways.flat(), from, latex) && (newLineWorks(latex) || !from.some(isInequality));
    return numbers.some((number) => {
      const should = powers.has(number) ? otherPowers(number, /-\s*$/.test(to.latex.slice(0, number.at[0]))) : ways[0].flatMap((known) => shouldBe(number, to, known, valueOf(lastSide(from[0]), known)));
      return [...new Set(should)].some((text) => works(to.latex.slice(0, number.at[0]) + text + to.latex.slice(number.at[1])));
    });
  }) === true);
}
/** Numbers for the letters that make the old lines true. */
function waysToBeTrue(from, row) {
  const letters = [...lettersOfAll(from)];
  const start = new Map(letters.map((name, i) => [name, v.fromNumber(row[i % row.length])]));
  // Where 2x>6 changes sign is where 2x=6.
  const equations = from.filter((line) => !line.isExpression).map((line) => ({ ...line, relations: line.relations.map((relation) => ({ ...relation, signs: relation.signs.map(() => '=') })) }));
  if (!equations.length) return [start];
  const { found, complete } = solutions(equations, letters, start);
  // In e^{2x}-3e^x+2=0, the solver may miss a solution, and then a line that loses it looks right. 2^x=8 has only one.
  const once = letters.every((name) => equations.flatMap(allNodes).filter((node) => node.name === name).length === 1);
  return complete || once ? found.map(({ known }) => known).slice(0, 4) : [];
}
/** A quick test before the real one. It is also all there is for 3e^x+4e^x=7e^x, which the solver can't prove. */
function isTrueAt(ways, from, latex) {
  const line = readLine(latex);
  if (isInequality(line)) return true;
  return ways.length > 0 && ways.every((known) => workOut(line, known, valueOf(lastSide(from[0]), known))?.true);
}
/** e^{6x} that should be e^{5x} or e^{-6x}. An unknown power can't be solved for, so try the small ones. */
const otherPowers = ({ text }, hasMinus) => [...(hasMinus ? [] : [`{-${text}}`]), ...Array.from({ length: 21 }, (_, n) => `{${n}}`)];
/** The plain numbers that make one relation of a line true in place of the one it has. */
function shouldBe(number, line, known, borrowed) {
  const { sides } = line.relations.find((relation) => relation.sides.some((side) => side && [...nodes(side)].includes(number)));
  const i = sides.findIndex((side) => side && [...nodes(side)].includes(number));
  const other = sides[i === 0 ? 1 : i - 1];
  const wantedValue = other ? valueOf(other, known) : borrowed;
  return (wantedValue ? numbersThatGive(wantedValue, sides[i], number, known) : [])
    .map((value) => v.asRational(value))
    .filter((n) => n && n.n >= 0n && (n.d === 1n || line.latex.includes('.')))
    .map((n) => write(v.fromRational(n)));
}
/** What a number inside a tree must be, for the tree to come to `value`. */
function numbersThatGive(value, tree, number, known) {
  // For \sqrt{13x}, first work out the whole root, then square it, then find the 13.
  const root = [...nodes(tree)].find(({ type, inside, index }) => type === 'root' && [...nodes(inside)].includes(number) && (!index || /^\d+$/.test(index.text)));
  const unknown = root ?? number;
  const found = valueOf(replaceNode(tree, unknown, { type: 'letter', name: wanted, at: unknown.at }), known);
  const answers = found ? rootsOf(v.subtract(found, value).top, wanted).roots : [];
  if (!root) return answers;
  const index = q.rational(BigInt(root.index?.text ?? 2));
  return answers.flatMap((answer) => numbersThatGive(v.power(answer, index, () => {}), root.inside, number, known));
}
function replaceNode(tree, old, fresh) {
  if (tree === old) return fresh;
  return Object.fromEntries(Object.entries(tree).map(([key, part]) => [key, part?.type ? replaceNode(part, old, fresh) : part]));
}

/** =x^6 and =x^{5}: the same but for one number. */
function differsInOneNumber(a, b) {
  const [first, second] = [a, b].map((latex) => latex.match(/\\[a-zA-Z]+|\d+(?:\.\d+)?|[^\s{}]/g));
  const different = first.length === second.length ? first.flatMap((piece, i) => (piece === second[i] ? [] : [[piece, second[i]]])) : [];
  return different.length === 1 && different[0].every((piece) => /^\d/.test(piece));
}

/** Which terms of a side have the wrong size, and the line with that side put right. */
function mismatch(side, should, latex, known, old) {
  const fixed = latex.slice(0, side.at[0]) + write(should) + latex.slice(side.at[1]);
  const terms = termsOf(side, latex).map(({ node, negative }) => ({ node, value: signed(valueOf(node, known), negative) }));
  const simple = terms.every(({ value }) => value && p.asRational(value.bottom) && value.top.size <= 1);
  if (!simple || !p.asRational(should.bottom)) return { wrong: [], latex: fixed, sameKinds: false, alike: false };
  const kinds = (value) => [...value.top.keys()];
  const total = terms.reduce((sum, { value }) => v.add(sum, value), v.fromNumber(0));
  const gap = v.subtract(total, should);
  const isWrong = ({ value }) => kinds(value).some((kind) => gap.top.has(kind));
  const wrong = terms.filter(isWrong).map(({ node }) => node);
  const alike = terms.some((term) => !isWrong(term) && v.hasLetters(term.value));
  const inBoth = kinds(gap).every((kind) => total.top.has(kind) && should.top.has(kind));
  // 3x=12, then x=12, isn't a wrong sum, because there was nothing to add up.
  const sameKinds = (!old || /^(?:add|subtract)$/.test(old.type)) && inBoth;
  return { wrong, latex: fixed, oneTerm: inBoth && wrong.length === 1 && kinds(gap).every((kind) => isSameSignAndWhole(total.top.get(kind).c, should.top.get(kind).c)), sameKinds, alike };
}
/** 2x that should be 5x. Not -2x that should be 5x, and not 2x that should be 5x/6, which take two changes. */
const isSameSignAndWhole = (is, should) => should.d === 1n && is.n > 0n === should.n > 0n;
const signed = (value, negative) => (value && negative ? v.negate(value) : value);

const isSum = (tree) => /^(?:add|subtract)$/.test(withoutBrackets(tree).type);
/** Whether the old line has brackets to multiply out, such as 2(x+3) or (x+1)^2, that the new line no longer has. */
function leftOutBrackets(from, to) {
  const products = (line) =>
    allNodes(line).filter((node) => (node.type === 'multiply' && (isSum(node.left) || isSum(node.right))) || (node.type === 'power' && isSum(node.base)));
  const kept = new Set(products(to).map((node) => text(node, to.latex)));
  return from.some((line) => products(line).some((node) => !kept.has(text(node, line.latex))));
}

/** Only adding, taking away and multiplying, so a wrong number can only be a wrong sum. */
const isPlainArithmetic = (lines) =>
  lines.every((line) =>
    allNodes(line).every(
      ({ type, left, right }) => /^(?:number|letter|constant|negate|add|subtract|group)$/.test(type) || (type === 'multiply' && [left, right].some((part) => withoutBrackets(part).type === 'number')),
    ),
  );
