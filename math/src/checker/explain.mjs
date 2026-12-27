// Says what went wrong in a step that is already proven wrong.
//
// It mends the new line in the ways people usually slip, such as turning one sign around. When
// a mended line follows, that was the slip. `follows` tells whether a line would be right.
import * as p from '../polynomial.mjs';
import * as v from '../value.mjs';
import { attempt } from '../attempt.mjs';
import { write } from '../write.mjs';
import { allNodes, bare, nodes, readLine, sidesOf, termsOf } from './line.mjs';
import { valueOf, workOut } from './numbers.mjs';
import { solve } from './solve.mjs';

const mostTries = 24;

/** { reason, parts, fix }. Without a clear cause, the reason is `other` and nothing is pointed at. */
export function explain({ work, general }, step, follows) {
  const { from, to } = work;
  const inNew = (at) => ({ line: step.to.line, at });
  let left = mostTries;
  const mends = (latex) => left-- > 0 && follows(latex);

  const turned = turnedAround(to);
  if (turned && mends(turned.latex)) return { reason: 'inequality-direction', parts: [inNew(turned.at)], fix: turned.latex };

  const terms = sidesOf(to).flatMap((side) => everyTerm(side, to.latex));
  for (const term of terms) {
    const fix = flip(to.latex, term);
    if (fix && mends(fix)) return { reason: crossed(from, to, term) ? 'moved-term' : 'sign', parts: [inNew(term.node.at)], fix };
  }
  // -(x-7) written as -x-7 has one sign wrong, but -(-x+7) written as -x+7 has two.
  for (const [i, first] of terms.entries()) {
    for (const second of terms.slice(i + 1)) {
      // The later one first, so that the earlier one's place doesn't change.
      const [early, late] = first.node.at[0] < second.node.at[0] ? [first, second] : [second, first];
      const once = flip(to.latex, late);
      const fix = once && flip(once, early);
      if (fix && mends(fix)) return { reason: 'sign', parts: [early, late].map(({ node }) => inNew(node.at)), fix };
    }
  }
  const compared = attempt(() => compare(work, general));
  const { wrong = [], latex, sameKinds } = compared ?? {};
  const putRight = latex && follows(latex) ? { fix: latex } : {};

  const lost = attempt(() => lostSolution(work, general));
  if (lost && !lost.problem) {
    return { reason: 'lost-solution', parts: [], ...(lost.latex && follows(lost.latex) && { fix: lost.latex }) };
  }

  const misread = from[0].every || !isPlainArithmetic([from[0]]) ? null : signInOldLine(from[0], to, follows);
  if (misread) {
    const parts = [{ line: step.from[0].line, at: misread.term.node.at }];
    return { reason: misread.moved ? 'moved-term' : 'sign', parts, ...putRight };
  }

  const reason = leftOutBrackets(from, to) ? 'expansion' : sameKinds && isPlainArithmetic([...from, to]) ? 'arithmetic' : 'other';
  return { reason, parts: wrong.map(inNew), ...putRight };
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

/** The line with the sign in front of one term turned around. */
function flip(latex, { node, negative, operator }) {
  if (operator === null) return `${latex.slice(0, node.at[0])}-${latex.slice(node.at[0])}`;
  if (/^\\pm/.test(latex.slice(operator))) return null;
  const starts = /(?:^|[=<>({[]|\\l?eq?|\\geq?|\\lor|\\\\)\s*$/.test(latex.slice(0, operator));
  return latex.slice(0, operator) + (negative ? (starts ? '' : '+') : '-') + latex.slice(operator + 1);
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
function signInOldLine(before, to, follows) {
  const [sides, after] = [equationSides(before), equationSides(to)];
  for (const side of sidesOf(before)) {
    for (const term of everyTerm(side, before.latex).slice(0, mostTries)) {
      const other = flip(before.latex, term);
      if (!other || !follows.from(other)) continue;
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

/** Compares the new line with what it should have come to: { wrong, latex, sameKinds }. */
function compare({ from, to }, { found }) {
  if (from.length > 1 && !to.continued) return null;
  if (to.relations.length !== 1 || found.length !== 1) return null;
  const { known } = found[0];
  const { sides } = to.relations[0];
  if (to.continued) {
    const should = valueOf(from[0].relations.at(-1).sides.at(-1), known);
    const values = sides.slice(1).map((side) => valueOf(side, known));
    const first = values.findIndex((value) => !value || !should || !v.equal(value, should));
    return first < 0 || !should || !values[first] ? null : mismatch(sides[first + 1], should, to.latex, known);
  }
  // 2(n+1)=-12, then 2n+1=-12: one side is right, so the other must equal the side it came from.
  const before = equationSides(from[0]);
  const after = equationSides(to);
  if (!before || !after) return null;
  const values = [...before, ...after].map((side) => valueOf(side, new Map()));
  if (values.includes(null)) return null;
  const [a, b, x, y] = values;
  if (v.equal(b, y) && !v.equal(a, x)) return mismatch(after[0], a, to.latex, new Map());
  if (v.equal(a, x) && !v.equal(b, y)) return mismatch(after[1], b, to.latex, new Map());
  return null;
}

/** Which terms of a side have the wrong size, and the line with that side put right. */
function mismatch(side, should, latex, known) {
  const fixed = latex.slice(0, side.at[0]) + write(should) + latex.slice(side.at[1]);
  const terms = termsOf(side, latex).map(({ node, negative }) => ({ node, value: signed(valueOf(node, known), negative) }));
  const simple = terms.every(({ value }) => value && p.asRational(value.bottom) && value.top.size <= 1);
  if (!simple || !p.asRational(should.bottom)) return { wrong: [], latex: fixed, sameKinds: false };
  const kinds = (value) => [...value.top.keys()];
  const total = terms.reduce((sum, { value }) => v.add(sum, value), v.fromNumber(0));
  const gap = v.subtract(total, should);
  const wrong = terms.filter(({ value }) => kinds(value).some((kind) => gap.top.has(kind))).map(({ node }) => node.at);
  const sameKinds = kinds(gap).every((kind) => total.top.has(kind) && should.top.has(kind));
  return { wrong, latex: fixed, sameKinds };
}
const signed = (value, negative) => (value && negative ? v.negate(value) : value);

const isSum = (tree) => /^(?:add|subtract)$/.test(bare(tree).type);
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
      ({ type, left, right }) => /^(?:number|letter|constant|negate|add|subtract|group)$/.test(type) || (type === 'multiply' && [left, right].some((part) => bare(part).type === 'number')),
    ),
  );
