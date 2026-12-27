// When to say nothing, whatever the numbers say.
//
// The first function has the rules every checker must follow, from "When to answer unsure" in
// formats/README.md. The second has our own: work that students write all the time and that is
// fine, but that looks wrong to anything that takes each equals sign at its word.
import { tokens } from '../../../formats/latex.mjs';
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { lettersIn } from '../read.mjs';
import { allNodes, bare, nodes, sidesOf, termsOf } from './line.mjs';
import { valueOf } from './numbers.mjs';

const nothing = new Map();
const minus = (all, some) => [...all].filter((x) => !some.has(x));
const isEquation = (line) => line.relations.every(({ signs }) => signs.every((s) => s === '='));
const isInequality = (line) => line.relations.every(({ signs }) => signs.every((s) => /[<>]/.test(s)));
export const lettersOfAll = (lines) => new Set(lines.flatMap((line) => [...line.letters]));

/** Whether the shared format says this can't be judged. */
export function cannotJudge({ from, earlier, to }) {
  const [before] = from;
  const known = lettersOfAll(from);
  if (to.bare) return true;
  // An expression doesn't become an equation, and 2x+6=10 can't go on with "=2x".
  if (before.bare && !to.continued) return true;
  if (to.continued && !before.bare && !before.continued && !before.name) return true;
  // "=2x" may carry on from an equation that was already written that way.
  if (before.continued && earlier.some((line) => !line.name)) return true;
  if (from.slice(1).some((line) => line.continued)) return true;
  if (minus(to.letters, known).length) return true;
  if (from.length === 1 && !before.every) {
    const named = to.continued ? before.name : null;
    if (minus(known, to.letters).some((letter) => letter !== named)) return true;
  }
  // x^2-4>0, then x^2-4=0, looks for where it changes sign. "< 1/n" after an expression is a bound.
  if (to.continued) return !isEquation(to) || !(before.bare || isEquation(before));
  const statements = from.filter((line) => !line.bare);
  return !((isEquation(to) && statements.every(isEquation)) || (isInequality(to) && statements.every(isInequality)));
}

/** Whether this looks like good work that only seems wrong. */
export function looksDeliberate(work) {
  return [finished, addsLines, constantRenamed, differentials, swapped, nextOfItsKind, calculus, matrixSize].some((rule) => rule(work));
}

/** x=3 is an answer, so what comes next is another answer, or something new. The same goes for x=3 or x=-2. */
const finished = ({ from }) =>
  from.length === 1 && !from[0].continued && !from[0].bare && from[0].relations.every(({ sides }) => sides.length === 2 && sides[0].type === 'letter' && isPlainNumber(sides[1]));

/** A number with nothing left to work out, such as -3, 0.5 or 3/4, but not 6/4. */
function isPlainNumber(tree) {
  if (tree.type === 'negate') return isPlainNumber(tree.inside);
  if (tree.type === 'number') return true;
  if (tree.type !== 'divide' || tree.left.type !== 'number' || tree.right.type !== 'number') return false;
  if (/\./.test(tree.left.text + tree.right.text)) return false;
  return BigInt(tree.right.text) > 1n && q.gcd(BigInt(tree.left.text), BigInt(tree.right.text)) === 1n;
}

/** Writing a second equation under the first makes a system. It doesn't follow from anything. */
const addsLines = ({ from, to }) => to.every && to.relations.length > from.reduce((sum, line) => sum + (line.bare ? 0 : line.every ? line.relations.length : 1), 0);

/** 2C is as good a constant as C, so people keep the same letter. A small c or k counts when it is added on. */
function constantRenamed({ from, to }) {
  const lines = [...from, to];
  const letters = lettersOfAll(lines);
  if (letters.size < 2) return false;
  if ([...letters].some((name) => /^[CK]$|^[CcKk]_/.test(name))) return true;
  const addedOn = (node) => node.type === 'letter' && /^[ck]$/.test(node.name);
  const times = (node) => (node.type === 'multiply' && bare(node.left).type === 'number' ? node.right : node);
  return lines.some((line) =>
    allNodes(line).some((node) => /^(?:add|subtract)$/.test(node.type) && termsOf(node, line.latex).some((term) => addedOn(bare(times(term.node))))),
  );
}

/** In y dy = x dx, the d isn't a number. */
const differentials = ({ from, to }) =>
  [...from, to].some((line) => {
    const pieces = tokens(line.latex);
    return line.letters.has('d') && pieces.some((piece, i) => piece === 'd' && /^(?:[a-zA-Z]|\\(?:theta|phi|rho|tau))$/.test(pieces[i + 1] ?? ''));
  });

const gapOf = (line) => {
  const [relation, ...more] = line.relations;
  if (more.length || relation.sides.length !== 2 || relation.sides.includes(null)) return null;
  const [a, b] = relation.sides.map((side) => valueOf(side, nothing));
  return a && b && v.subtract(a, b);
};

/** Swapping x and y finds the inverse of a function. The writer may tidy up in the same step. */
function swapped({ from, to }) {
  const before = from.length === 1 && gapOf(from[0]);
  if (!before || v.isZero(before)) return false;
  const letters = [...to.letters];
  return letters.some((a, i) =>
    letters.slice(i + 1).some((b) => {
      const swap = new Map([[a, v.fromAtom(b)], [b, v.fromAtom(a)]]);
      const [relation, ...more] = to.relations;
      if (more.length || relation.sides.length !== 2) return false;
      const sides = relation.sides.map((side) => valueOf(side, swap));
      if (sides.includes(null)) return false;
      return !v.hasLetters(v.divide(v.subtract(...sides), before, () => {}));
    }),
  );
}

/** Whether a side is already as simple as it gets: no brackets, and nothing to collect. */
function isTidy(tree, latex) {
  if ([...nodes(tree)].some(({ type }) => /^(?:group|root|absolute|factorial)$/.test(type))) return false;
  const value = valueOf(tree, nothing);
  return value !== null && !v.isZero(value) && p.asRational(value.bottom) !== null && termsOf(tree, latex).length === p.terms(value.top).length;
}

/** x+y=5, then x-y=1, or y=2x+3, then y=-x+9. The first has nothing left to simplify, so the second is a new equation. */
function nextOfItsKind({ from, to }) {
  if (from.length > 1 || to.continued || from[0].bare || from[0].continued || to.letters.size < 2) return false;
  const lines = [from[0], to];
  if (lines.some(({ relations }) => relations.length > 1 || relations[0].sides.length !== 2)) return false;
  const [before, after] = lines.map((line) => line.relations[0].sides.map((tree) => ({ tree, tidy: isTidy(tree, line.latex) || isZero(tree), letters: lettersIn(tree).size })));
  if (from[0].name && from[0].name === to.name) return before[1].tidy;
  const standard = ([left, right]) => left.tidy && right.tidy && left.letters === to.letters.size && right.letters === 0;
  return standard(before) && standard(after);
}
const isZero = (tree) => tree.type === 'number' && Number(tree.text) === 0;

function derivative(value, letter) {
  if (!p.asRational(value.bottom)) return null;
  const top = p.terms(value.top).reduce((sum, { c, m }) => {
    const power = p.powerOf(m, letter);
    const lower = m.map(([atom, n]) => [atom, atom === letter ? q.add(n, q.rational(-1n)) : n]);
    return power.n === 0n ? sum : p.add(sum, p.term(q.multiply(c, power), lower));
  }, new Map());
  return v.divide(v.fromPolynomial(top), v.fromPolynomial(value.bottom), () => {});
}

/** x^3, then =3x^2. The equals sign is wrong, but the writer took a derivative and got it right. */
function calculus({ from, to }) {
  if (!to.continued && !(from[0].name && from[0].name === to.name)) return false;
  const before = valueOf(from[0].relations.at(-1).sides.at(-1), nothing);
  if (!before) return false;
  return sidesOf(to).some((side) => {
    const after = valueOf(side, nothing);
    return after && [...to.letters].some((letter) => [[before, after], [after, before]].some(([a, b]) => {
      const slope = derivative(a, letter);
      return slope && !v.isZero(slope) && v.equal(slope, b);
    }));
  });
}

/** |2A| is 8|A| when A is a 3 by 3 matrix. */
const matrixSize = ({ from, to }) =>
  [...from, to].some((line) => allNodes(line).some((node) => node.type === 'absolute' && [...lettersIn(node)].some((name) => /^[A-Z]/.test(name))));

/** Letters that must be above zero in a proof with several letters, because v^2=2gh, then v=\sqrt{2gh}, is how physics is written. */
export function mustBePositive(lines) {
  const found = new Set();
  for (const line of lines) {
    for (const side of sidesOf(line)) {
      const value = valueOf(side, nothing);
      for (const letter of lettersIn(side)) {
        const once = value && !p.atoms(value.bottom).has(letter) && p.terms(value.top).every(({ m }) => q.compare(p.powerOf(m, letter), q.one) <= 0);
        if (!once) found.add(letter);
      }
    }
  }
  return found;
}

const hasDecimal = (tree) => [...nodes(tree)].some((node) => node.type === 'number' && node.text.includes('.'));
const isWhole = (tree) => /^-?\d+$/.test(tree.type === 'negate' ? `-${tree.inside.text}` : (tree.text ?? ''));

/**
 * Whether two sides differ only because a number was rounded, as in x=0.67 for 2/3.
 * `sizes` are how big the numbers in each side get, so that 3(0.667)-2=0 counts too.
 */
export function isRounding(trees, values, sizes, decimals) {
  const gap = Math.abs(values[0] - values[1]);
  // Can't tell how far apart they are, so don't hold it against the writer.
  if (Number.isNaN(gap)) return true;
  if (decimals || trees.some((tree) => tree && hasDecimal(tree))) return gap <= 0.15 * Math.max(...sizes);
  return [0, 1].some((i) => trees[i] && isWhole(trees[i]) && !Number.isInteger(values[1 - i]) && gap < 1);
}
export const usesDecimals = (lines) => lines.some((line) => sidesOf(line).some(hasDecimal));
