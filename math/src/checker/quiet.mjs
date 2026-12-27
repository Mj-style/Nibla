// When to say nothing, whatever the numbers say.
//
// `cannotJudge` has the rules every checker must follow, from "When to answer unsure" in
// formats/README.md. The rest are ours: work that students write all the time and that is fine,
// but that looks wrong to anything that takes each equals sign at its word.
// docs/adr/0007 has the reasons.
import { tokens } from '../../../formats/latex.mjs';
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { lettersIn } from '../read.mjs';
import { allNodes, isEquation, isInequality, lastSide, lettersOfAll, nodes, sidesOf, termsOf, withoutBrackets } from './line.mjs';
import { toNumber, valueOf, workOut } from './numbers.mjs';

const without = (all, some) => [...all].filter((x) => !some.has(x));
const isStatement = (line) => !line.isExpression && !line.continued;

/** Whether the shared format says this can't be judged. */
export function cannotJudge({ from, earlier, to }) {
  const [before] = from;
  const known = lettersOfAll(from);
  if (to.isExpression) return true;
  // x^2-4, then x^2-4=0, or x^2-4, =(x-2)(x+2), (x-2)(x+2)=0. The writer has set it to zero.
  if (!isStatement(before) && !to.continued) return true;
  // 2x+6=10 can't go on with "=2x", even if an earlier line already did.
  if (to.continued && isStatement(before) && !before.name) return true;
  if (before.continued && earlier.some((line) => !line.name)) return true;
  if (from.slice(1).some((line) => line.continued)) return true;
  // After 2\pm3, "=5" could carry on from either one.
  if (to.continued && before.relations.length > 1) return true;
  if (without(to.letters, known).length) return true;
  if (from.length === 1 && !before.every) {
    const named = to.continued ? before.name : null;
    if (without(known, to.letters).some((letter) => letter !== named)) return true;
  }
  // x^2-4>0, then x^2-4=0, looks for where it changes sign. "< 1/n" after an expression is a bound.
  if (to.continued) return !isEquation(to) || !(before.isExpression || isEquation(before));
  const statements = from.filter((line) => !line.isExpression);
  return !((isEquation(to) && statements.every(isEquation)) || (isInequality(to) && statements.every(isInequality)));
}

/** Whether this looks like good work that only seems wrong. */
export const looksDeliberate = (work) => habits.some((habit) => habit(work));

const habits = [
  /** Writing a second equation under the first makes a system. It doesn't follow from anything. */
  function addsLines({ from, to }) {
    const count = (line) => (line.isExpression ? 0 : line.every ? line.relations.length : 1);
    return to.every && to.relations.length > from.reduce((sum, line) => sum + count(line), 0);
  },

  /** y=x^2-4, then y=0=x^2-4, sets y to zero on the way. */
  ({ to }) => isStatement(to) && to.relations.some(({ sides }) => sides.length > 2),

  /** x=3 is an answer, so what comes next is another answer, or something new. */
  function finished({ from, to }) {
    if (from.length > 1 || !isAnswer(from[0])) return false;
    const values = from[0].relations.map(({ sides }) => sides[1]);
    if (values.every(isPlainNumber)) return true;
    // x=2+3, then x=2-3. A line that worked something out would be shorter.
    return isAnswer(to) && Math.min(...sidesOf(to).filter((side) => side.type !== 'letter').map(length)) >= Math.max(...values.map(length));
  },

  /** x-2=0, then x+1=0, are the two cases of a product. 2x-3=5, then 2x-3=-5, are those of |2x-3|=5. */
  function nextCase({ from, to }) {
    if (from.length > 1 || to.continued || to.letters.size !== 1 || [from[0], to].some((line) => line.relations.length > 1)) return false;
    const [[a, b], [x, y]] = [from[0], to].map((line) => line.relations[0].sides);
    const [first, second] = [b, y].map((side) => valueOf(side));
    if (!first || !second) return false;
    if (v.isZero(first) && v.isZero(second)) return isTidy(a, from[0].latex) && isLine(a) && isLine(x);
    return text(a, from[0]) === text(x, to) && v.isZero(v.add(first, second));
  },

  /** 2C is as good a constant as C, so people keep the same letter. A small c or k counts when it is added on. */
  function constantRenamed({ from, to }) {
    const lines = [...from, to];
    const letters = lettersOfAll(lines);
    if (letters.size < 2) return false;
    if ([...letters].some((name) => /^[CK]$|^[CcKk]_/.test(name))) return true;
    const addedOn = (node) => node.type === 'letter' && /^[ck]$/.test(node.name);
    const times = (node) => (node.type === 'multiply' && withoutBrackets(node.left).type === 'number' ? node.right : node);
    return lines.some((line) =>
      allNodes(line).some((node) => /^(?:add|subtract)$/.test(node.type) && termsOf(node, line.latex).some((term) => addedOn(withoutBrackets(times(term.node))))),
    );
  },

  /** x=\pi/4+2\pi n: each n is any whole number, not the same one all along. */
  ({ from, to }) => from.some((line) => line.relations.length > 1) && [...from, to].some((line) => /\\pi/.test(line.latex)) && ['n', 'k', 'm'].some((name) => to.letters.has(name)),

  /** In y dy = x dx, the d isn't a number. */
  function differentials({ from, to }) {
    return [...from, to].some((line) => {
      const pieces = tokens(line.latex);
      return line.letters.has('d') && pieces.some((piece, i) => piece === 'd' && /^(?:[a-zA-Z]|\\(?:theta|phi|rho|tau))$/.test(pieces[i + 1] ?? ''));
    });
  },

  /** 2km+500m: the letters are units. */
  ({ from, to }) => [...from, to].some((line) => /\d\s*(?:\\[,;: ])*(?:km|cm|mm|nm|kg|mg|ms|m[lL]|cL|kN|kJ|kW|Hz|Pa|mol|min)(?![a-zA-Z])/.test(line.latex)),

  /** 12\cdot2, then =24+1=25: the writer adds something new to what they have so far. */
  function runsOn({ from, to }) {
    const next = to.continued && to.relations[0].sides[1];
    const goesOn = ({ type }) => /^(?:add|subtract|multiply|divide)$/.test(type);
    if (!next || !goesOn(next)) return false;
    const before = valueOf(lastSide(from[0]));
    for (let start = next.left; ; start = start.left) {
      const value = valueOf(start);
      if (before && value && v.equal(before, value)) return true;
      if (!goesOn(start)) return false;
    }
  },

  /** x+y=5, then x-y=1, or y=2x+3, then y=-x+9. The first has nothing left to simplify, so the second is a new equation. */
  function nextEquation({ from, to }) {
    if (from.length > 1 || to.continued || !isStatement(from[0]) || to.letters.size < 2) return false;
    if ([from[0], to].some(({ relations }) => relations.length > 1 || relations[0].sides.length !== 2)) return false;
    const [before, after] = [from[0], to].map((line) => line.relations[0].sides.map((tree) => ({ tidy: isTidy(tree, line.latex), letters: lettersIn(tree).size })));
    if (from[0].name && from[0].name === to.name) return before[1].tidy;
    const standard = ([left, right]) => left.tidy && right.tidy && left.letters === to.letters.size && right.letters === 0;
    return standard(before) && standard(after);
  },

  /** x^3, then =3x^2. The equals sign is wrong, but the writer took a derivative or an integral and got it right. */
  function calculus({ from, to }) {
    if (!to.continued && !(from[0].name && from[0].name === to.name)) return false;
    const before = lastSide(from[0]);
    return sidesOf(to).some((after) =>
      [...lettersIn(after), ...lettersIn(before)].some((letter) => isSlope(before, after, letter) || isSlope(after, before, letter) || isSlope(before, after, letter, 2)),
    );
  },

  /** |2A| is 8|A| when A is a 3 by 3 matrix. */
  ({ from, to }) => [...from, to].some((line) => allNodes(line).some((node) => node.type === 'absolute' && [...lettersIn(node)].some((name) => /^[A-Z]/.test(name)))),
];

/** x=5, or x=3\lor x=-2: letters on the left, and only numbers on the right. */
const isAnswer = (line) => isStatement(line) && line.relations.every(({ sides }) => sides.length === 2 && sides[0].type === 'letter' && lettersIn(sides[1]).size === 0);
const length = (tree) => [...nodes(tree)].filter(({ type }) => /^(?:number|constant|root)$/.test(type)).length;
const text = (tree, line) => line.latex.slice(...tree.at).replace(/\s/g, '');

/** A number with nothing left to work out, such as -3, 0.5 or 3/4, but not 6/4. */
function isPlainNumber(tree) {
  if (tree.type === 'negate') return isPlainNumber(tree.inside);
  if (tree.type === 'number' || tree.type === 'constant') return true;
  if (tree.type !== 'divide' || tree.left.type !== 'number' || tree.right.type !== 'number') return false;
  if (/\./.test(tree.left.text + tree.right.text)) return false;
  return BigInt(tree.right.text) > 1n && q.gcd(BigInt(tree.left.text), BigInt(tree.right.text)) === 1n;
}

/** Whether a side is already as simple as it gets: no brackets, and nothing to collect. */
function isTidy(tree, latex) {
  if (tree.type === 'number') return true;
  if ([...nodes(tree)].some(({ type }) => /^(?:group|root|absolute|factorial)$/.test(type))) return false;
  const value = valueOf(tree);
  return value !== null && !v.isZero(value) && p.asRational(value.bottom) !== null && termsOf(tree, latex).length === p.terms(value.top).length;
}
/** Whether every term has at most one letter, to the first power. */
function isLine(tree) {
  const value = valueOf(tree);
  return Boolean(value && p.asRational(value.bottom) && p.terms(value.top).every(({ m }) => m.filter(([atom]) => p.isLetter(atom)).every(([, power]) => q.compare(power, q.one) === 0)));
}

/** Whether `after` is the slope of `before`, or the slope of that. Judged at three places, by going a little to each side. */
function isSlope(before, after, letter, order = 1) {
  const others = [...lettersIn(before), ...lettersIn(after)];
  let tested = 0;
  for (const place of [2n, 3n, 5n]) {
    const at = (n, d) => new Map([...others.map((name, i) => [name, v.fromNumber(3 + i)]), [letter, v.fromRational(q.rational(place * d + n, d))]]);
    const height = (n, d) => {
      const value = valueOf(before, at(n, d));
      return value ? toNumber(value) : NaN;
    };
    const estimate = (d) => (order === 1 ? ((height(1n, d) - height(-1n, d)) * Number(d)) / 2 : (height(1n, d) - 2 * height(0n, 1n) + height(-1n, d)) * Number(d) ** 2);
    const slope = (4 * estimate(32n) - estimate(16n)) / 3; // Richardson's trick: cancels most of the error
    const value = valueOf(after, at(0n, 1n));
    if (!value || Number.isNaN(slope)) continue;
    const claimed = toNumber(value);
    if (!(Math.abs(slope - claimed) <= 1e-3 * Math.max(Math.abs(claimed), 1e-3))) return false;
    tested += 1;
  }
  return tested > 1;
}

// ---- After trying numbers ----

/**
 * Whether a step is right in some sensible part of the number line. The writer may know that x is
 * above 3, that a speed is positive, or that a is bigger than b, and then it isn't a slip.
 */
export function rightSomewhere(work, { points, groups, free }) {
  const { from, beside, to } = work;
  const holds = (list) => list.length > 0 && list.every((point) => point.holds);
  if (losesFreeLetter(work, free)) return true;
  // One answer out of several that two equations give together, such as one of the two times h is 15.
  if ((from.length > 1 || from[0].every) && points.some((point) => point.holds)) return true;
  // The same for x=3\lor x=-2, then x=3. The writer has seen both and picked one.
  if (from[0].relations.length > 1 && points.some((point) => point.holds)) return true;
  // x=2 beside a wrong x=-3: the wrong one gets the mark.
  if (points.some((point) => point.holds) && beside.some((line) => isEquation(line) && !points.some(({ values }) => workOut(line, values)?.true))) return true;
  // A step may be right for one letter and wrong for another. From ax=a^2b, x=ab only
  // fails for a=0, which the writer surely ruled out. So it must fail whichever letter we solve for.
  if (groups.some(holds)) return true;

  if (isInverse(work, points)) return true;

  const [letter, ...others] = points[0].letters;
  if (!others.length) {
    // With one equation and one letter there is nothing left to choose: x^2=25, then x=5, is a slip.
    if (!free.size) return false;
    if (isInequality(to) && isLinear(letter, [...from, to])) return false;
  }
  const enough = free.size ? 3 : 1;
  return regions(points[0].letters).some((isIn) => {
    const inside = points.filter(({ values }) => isIn((name) => toNumber(values.get(name))));
    return inside.length >= enough && holds(inside);
  });
}

/** Swapping x and y finds the inverse of a function. The writer may tidy up in the same step. */
function isInverse({ from, to }, points) {
  if (from.length > 1 || to.continued) return false;
  const letters = [...to.letters];
  return letters.some((a, i) =>
    letters.slice(i + 1).some((b) => {
      const swapped = points.map(({ values }) => workOut(to, new Map([...values, [a, values.get(b)], [b, values.get(a)]]))).filter(Boolean);
      return swapped.length > 2 && swapped.every((worked) => worked.true);
    }),
  );
}

/** Parts of the number line, each as a test on the letters' values. */
function regions(letters) {
  const every = (test) => (value) => letters.every((name) => test(value(name)));
  const each = letters.flatMap((name) => [
    (value) => value(name) > 0,
    (value) => value(name) < 0,
    (value) => value(name) > 1,
    (value) => value(name) < 1,
    (value) => Math.abs(value(name)) < 1,
    (value) => value(name) > 13,
  ]);
  const positive = every((n) => n > 0);
  const pairs = letters.flatMap((a) => letters.filter((b) => b !== a).flatMap((b) => [(value) => value(a) > value(b), (value) => positive(value) && value(a) > value(b)]));
  return [positive, every((n) => n < 0), every((n) => n > 50), every((n) => n > 0 && n < 14), ...each, ...pairs];
}

function isLinear(letter, lines) {
  return lines.every((line) =>
    sidesOf(line).every((side) => {
      const value = valueOf(side);
      return value && p.asRational(value.bottom) && p.terms(value.top).every(({ m }) => q.compare(p.powerOf(m, letter), q.one) <= 0);
    }),
  );
}

/** x+y=5, then x=2, picks a number for a letter that could be anything. */
function losesFreeLetter({ from, to }, free) {
  const named = to.continued ? from[0].name : null;
  const mustStay = [...free].filter((letter) => letter !== named && from.some((line) => line.letters.has(letter)));
  return to.relations.some(({ sides }) => {
    const letters = new Set(sides.flatMap((side) => [...lettersIn(side)]));
    return mustStay.some((letter) => !letters.has(letter));
  });
}

/**
 * x+y=9, then x=2y, is usually the second of two equations. So with several letters, a step must
 * look like the line before it: either we know what went wrong, or part of the line is right.
 */
export const looksNew = ({ from, to }, { alike }) => from.length === 1 && !from[0].every && !to.continued && to.letters.size > 1 && !alike;
