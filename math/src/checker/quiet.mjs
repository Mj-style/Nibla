// When to say nothing, whatever the numbers say.
//
// `cannotJudge` has the rules every checker must follow, from "When to answer unsure" in
// formats/README.md. The rest are ours: work that students write all the time and that is fine,
// but that looks wrong to anything that takes each equals sign at its word.
// docs/adr/0007 has the reasons.
import { hasDerivative } from '../../../formats/derivative.mjs';
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import * as v from '../value.mjs';
import { lettersIn } from '../read.mjs';
import { allNodes, isEquation, isInequality, lastSide, lettersOfAll, nodes, sidesOf, termsOf, withoutBrackets } from './line.mjs';
import { coefficients, degree, toNumber, valueOf, workOut } from './numbers.mjs';
import { insidesOf, orderOf, solutions, turningPlaces } from './points.mjs';
import { isApproximation, isSumForE } from './series.mjs';
import { replaceLetter, rootsOf } from './solve.mjs';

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
    if (v.isZero(first) && v.isZero(second)) {
      // 3x^2-6x=0, then 6x-6=0, goes on to the second derivative.
      return (isTidy(a, from[0].latex) && isLine(a) && isLine(x)) || isPartial(valueOf(a), valueOf(x), [...to.letters]);
    }
    return isPlainNumber(b) && text(a, from[0]) === text(x, to) && v.isZero(v.add(first, second));
  },

  /** 2C is as good a constant as C, so people keep the same letter. A c, k, A, B or D counts where integrating puts one. */
  function constantRenamed(work) {
    const lines = [...work.from, work.to];
    const letters = [...lettersOfAll(lines)];
    if (letters.length < 2) return false;
    const constants = letters.filter((name) => /^[CK]$|^[CcKk]_/.test(name));
    if (constants.length > 1) return true;
    if (constants.length) return isRenamed(constants[0], work, { orTurned: true }) !== false;
    // If it can't be tested, stay quiet.
    if (['c', 'k', 'A', 'B', 'D'].some((name) => letters.includes(name) && mayTurn(name, work, letters) && isRenamed(name, work, { orTurned: true }) !== false)) {
      return true;
    }
    const times = (node) => (node.type === 'multiply' && withoutBrackets(node.left).type === 'number' ? node.right : node);
    const isAdded = (name) => (term) => withoutBrackets(times(term.node)).name === name;
    const sums = lines.flatMap((line) => allNodes(line).filter(({ type }) => /^(?:add|subtract)$/.test(type)).map((node) => termsOf(node, line.latex)));
    // |y|=e^c e^x, then y=ce^x, does it with a c in a power.
    const inPower = (name) => lines.some((line) => allNodes(line).some(({ type, exponent }) => type === 'power' && lettersIn(exponent).has(name)));
    return ['c', 'k'].some((name) => (inPower(name) || sums.some((terms) => terms.some(isAdded(name)))) && isRenamed(name, work) === true);
  },

  /** x=\pi/4+2\pi n: each n is any whole number, not the same one all along. */
  ({ from, to }) => from.some((line) => line.relations.length > 1) && [...from, to].some((line) => /\\pi/.test(line.latex)) && ['n', 'k', 'm'].some((name) => to.letters.has(name)),

  /** In y dy = x dx, the d isn't a number, however it is written. The proof checker shares this rule. \partial, \int, \over and y' never get here, because they can't be read. */
  ({ from, earlier, beside, to }) => [...from, ...earlier, ...beside, to].some((line) => hasDerivative(line.latex)),

  /** 2km+500m: the letters are units. */
  ({ from, to }) => [...from, to].some((line) => /\d\s*(?:\\[,;: ])*(?:km|cm|mm|nm|kg|mg|ms|m[lL]|cL|kN|kJ|kW|Hz|Pa|mol|min|k?\\Omega)(?![a-zA-Z])/.test(line.latex)),

  /** 12\cdot2, then =24+1=25: the writer adds something new to what they have so far. */
  function runsOn({ from, to }) {
    const next = to.continued && to.relations[0].sides[1];
    const goesOn = ({ type }) => /^(?:add|subtract|multiply|divide)$/.test(type);
    if (!next) return false;
    const before = valueOf(lastSide(from[0]));
    if (before && !to.letters.size && !v.hasLetters(before)) {
      const has = (tree) => {
        const value = valueOf(tree);
        return value !== null && v.equal(before, value);
      };
      // 3^2+4^2, then =25=5, takes a root on the way. \sqrt{9+16}, then =9+16=25=5, gets there in the end. 3^2+4^2, then =\sqrt{25}=5, starts from the 25.
      if (has(lastSide(to)) || (has(next) && to.relations[0].sides.length > 2) || (next.type !== 'negate' && [...nodes(next)].some((node) => node !== next && has(node)))) return true;
    }
    for (let start = next.left; start && goesOn(next); start = start.left) {
      const value = valueOf(start);
      if (before && value && v.equal(before, value)) return true;
      if (!goesOn(start)) return false;
    }
    return false;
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
    const partial = (after) => isPartial(valueOf(before), valueOf(after), [...to.letters]) || isPartial(valueOf(after), valueOf(before), [...to.letters]);
    if (sidesOf(to).some((side) => partial(side))) return true;
    return sidesOf(to).some((after) =>
      [...lettersIn(after), ...lettersIn(before)].some((letter) => isSlope(before, after, letter) || isSlope(after, before, letter) || isSlope(before, after, letter, 2)),
    );
  },

  /** \frac{1}{1-x}, then =1+x+x^2, keeps the first terms of a series. The equals sign should be \approx. */
  isApproximation,
  isSumForE,

  /** (1-\lambda)(2-\lambda)-6, then =\lambda^2-3\lambda-4=0. The algebra is right, and then it is set to zero. */
  function setToZero({ from, to }) {
    const { sides } = to.relations[0];
    const start = valueOf(lastSide(from[0]));
    const end = valueOf(lastSide(to));
    if (!to.continued || sides.length < 3 || !start || !end || !v.isZero(end) || !v.hasLetters(start)) {
      return false;
    }
    return sides.slice(1, -1).every((side) => {
      const value = valueOf(side);
      return value !== null && v.equal(value, start);
    });
  },

  /** -\pi/4, then =7\pi/4, is the same angle, a full turn further. So is 2x=-\pi/3, then 2x=5\pi/3. */
  function fullTurn({ from, to }) {
    if (from.length > 1 || [from[0], to].some(({ relations }) => relations.length > 1)) {
      return false;
    }
    if (!to.continued && text(sidesOf(from[0])[0], from[0]) !== text(sidesOf(to)[0], to)) {
      return false;
    }
    const [before, after] = [lastSide(from[0]), lastSide(to)].map((side) => valueOf(side));
    if (!before || !after) {
      return false;
    }
    const gap = v.subtract(after, before);
    if (v.hasLetters(gap) || v.isZero(gap) || ![from[0], to].every((line) => isPlainAngle(lastSide(line)))) {
      return false;
    }
    // -45, then =315, is in degrees.
    let turn = 360;
    if ([from[0], to].some(({ latex }) => /\\pi/.test(latex))) {
      turn = 2 * Math.PI;
    }
    // One of the two is the usual way to write it. 16\pi and 8\pi are more likely to be areas.
    const isUsual = [before, after].some((value) => v.hasLetters(value) || Math.abs(toNumber(value)) <= turn);
    const turns = toNumber(gap) / turn;
    return isUsual && Math.abs(turns) < 100 && Math.round(turns) !== 0 && Math.abs(turns - Math.round(turns)) < 1e-9;
  },

  /** 2x+1>5, then 3x-2<10, is a second condition. A step would have kept the 2, the 1 or the 5, or changed them all alike. */
  function nextInequality({ from, to }) {
    if (from.length > 1 || to.letters.size !== 1 || ![from[0], to].every(isInequality)) {
      return false;
    }
    const [letter] = to.letters;
    const [before, after] = [from[0], to].map((line) => numbersOf(line, letter));
    if (!before || !after) {
      return false;
    }
    // These are rounded, so 3 may come out as 3.0000000000000004.
    const isSame = (a, b) => Math.abs(a - b) <= 1e-9 * Math.abs(b);
    const ratios = before.map((number, i) => Math.abs(after[i] / number));
    // From 4x+8<20, 2x+2<5 divided the 8 and the 20 alike, so it is a step, and only the 4 went wrong. The sign has
    // to fit too: 3x-2<10 turned the 1 of 2x+1>5 around, but not the 5.
    const times = after[2] / before[2];
    const [sign, newSign] = [from[0], to].map((line) => line.relations[0].signs[0][0]);
    const isStep = isSame(after[1] / before[1], times) && (sign === newSign) === times > 0;
    return !isStep && !isSame(ratios[0], ratios[1]) && !isSame(ratios[0], ratios[2]) && !ratios.some((ratio) => isSame(ratio, 1));
  },

  /** \pi/4, then =45, goes from radians to degrees, and 60, then =\pi/3, goes back. */
  function degrees({ from, to }) {
    const [before, after] = [lastSide(from[0]), lastSide(to)].map((side) => valueOf(side));
    if (!before || !after || v.hasLetters(before) || v.hasLetters(after)) return false;
    const ratio = toNumber(after) / toNumber(before);
    return [ratio, 1 / ratio].some((times) => Math.abs(times / (180 / Math.PI) - 1) < 1e-9);
  },

  /** In |a|^2+2a\cdot b, the letters are vectors, and a\cdot b may be zero. */
  ({ from, to }) =>
    [...from, to].some((line) => allNodes(line).some(({ type }) => type === 'absolute')) && [...from, to].some(({ latex }) => /[a-zA-Z]\s*\\cdot\s*[a-zA-Z(]/.test(latex)),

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
/** \frac{7\pi}{4}, or one with +2\pi n behind it. 9\pi-4\pi, \pi\cdot4^2 and 2\pi\cdot2 still have to be worked out. */
function isPlainAngle(side) {
  const all = [...nodes(side)];
  const isNumber = (node) => lettersIn(node).size === 0;
  return !all.some((node) => {
    if (/^(?:add|subtract)$/.test(node.type)) {
      return isNumber(node.left) && isNumber(node.right);
    }
    if (node.type === 'multiply') {
      return isNumber(node.left) && withoutBrackets(node.right).type === 'number';
    }
    return node.type === 'power' && isNumber(node);
  });
}

/**
 * The 2, 1 and 5 of 2x+1>5, or null for a line that looks different. A line with only 2x on that side is on its way
 * to an answer.
 */
function numbersOf(line, letter) {
  const { sides } = line.relations[0];
  if (line.relations.length > 1 || sides.length !== 2 || !isTidy(sides[0], line.latex)) {
    return null;
  }
  const [left, right] = sides.map((side) => valueOf(side));
  if (!left || !right || !v.asRational(right) || v.isZero(right) || !isLine(sides[0])) {
    return null;
  }
  const parts = coefficients(left.top, letter);
  if (!parts || parts.size !== 2) {
    return null;
  }
  return [...[1, 0].map((power) => toNumber(v.divide(parts.get(power), v.fromPolynomial(left.bottom), () => {}))), toNumber(right)];
}
/** Whether every term has at most one letter, to the first power. */
function isLine(tree) {
  const value = valueOf(tree);
  return Boolean(value && p.asRational(value.bottom) && p.terms(value.top).every(({ m }) => m.filter(([atom]) => p.isLetter(atom)).every(([, power]) => q.compare(power, q.one) === 0)));
}

/**
 * Whether c or k could be a constant of integration that takes in a minus sign, as in -y=x+c, then y=-x+c.
 * Nobody can tell from the page alone, so it only has to look like one: a minus somewhere in the old line,
 * two other letters, and a constant in a place where integrating puts it. This misses real slips such as
 * y=2x-c, then 2x=y-c.
 */
function mayTurn(name, { from, to }, letters) {
  const variables = letters.filter((letter) => letter !== name && !/^[abcgkm]$/.test(letter));
  if (/^[ABD]$/.test(name) && isPartOfFormula(name, from, to)) {
    return false;
  }
  if (to.continued || variables.length !== 2 || !from.some(({ latex }) => latex.includes('-'))) return false;
  const others = letters.length > variables.length + 1;
  return from.some((line) => sidesOf(line).some((side) => termsAnywhere(side).some((term) => isConstantTerm(term, name, { isSide: term === side, others }))));
}
/**
 * Whether A, B or D belongs to a formula and doesn't come from integrating. A=-vt is solved for A. In y-B=8x, then
 * y=8x-B, the B was beside the y, and integrating puts it on the other side.
 */
function isPartOfFormula(name, from, to) {
  const solvedFor = sidesOf(to).map(withoutBrackets).filter(({ type }) => type === 'letter').map((side) => side.name);
  // proof.mjs can't check a line that starts with D=, so that one stays quiet.
  if (name !== 'D' && solvedFor.includes(name)) {
    return true;
  }
  const sideWith = (line) => {
    const side = sidesOf(line).find((one) => lettersIn(one).has(name));
    if (!side) {
      return new Set();
    }
    return new Set(without(lettersIn(side), new Set([name])));
  };
  const after = sideWith(to);
  return from.some((line) => {
    const before = sideWith(line);
    if (solvedFor.some((other) => before.has(other))) {
      return true;
    }
    // In y=2x-B, then y-B=2x, the B went from the x to the y. A constant of integration stays beside the x.
    if (before.size > 0 && after.size > 0 && without(before, after).length === before.size) {
      return true;
    }
    return allNodes(line).some((node) => isTimesDifference(node, name));
  });
}
/** 2(x-A) or \frac{x-A}{3}. Integrating gives +A, so this A was there before. */
function isTimesDifference({ type, left, right }, name) {
  if (type !== 'multiply' && type !== 'divide') {
    return false;
  }
  const isDifference = (node) => {
    const inside = withoutBrackets(node);
    return inside.type === 'subtract' && withoutBrackets(inside.right).name === name;
  };
  return isDifference(left) || (type === 'multiply' && isDifference(right));
}
/** A side, or the terms of every sum in it. */
const termsAnywhere = (side) => [side, ...[...nodes(side)].flatMap(({ type, left, right }) => (/^(?:add|subtract)$/.test(type) ? [left, right] : []))];
/**
 * x+2c and ke^{-t} have a constant. So does 1-y=kx, where kx is a whole side. In y-kx=4 the k belongs to a
 * formula, and so it does in mv=-kx, which has other letters like it.
 */
function isConstantTerm(term, name, { isSide, others }) {
  const factors = factorsAbove(term);
  if (!factors.some((factor) => factor.name === name)) return false;
  const rest = factors.filter((factor) => factor.name !== name);
  if (rest.some(({ type, exponent }) => type === 'power' && lettersIn(exponent).size > 0)) return true;
  return lettersIn(term).size === 1 || (isSide && !others);
}
/** What is multiplied together, leaving out what is below a fraction line. */
function factorsAbove(tree) {
  const { type, inside, left, right } = withoutBrackets(tree);
  if (type === 'negate') return factorsAbove(inside);
  if (type === 'multiply') return [...factorsAbove(left), ...factorsAbove(right)];
  return type === 'divide' ? factorsAbove(left) : [withoutBrackets(tree)];
}

/**
 * Whether a constant only stands for a different number now. Null if that can't be tested.
 * Turning c into -c counts only with `orTurned`, because it is usually a wrong sign.
 */
function isRenamed(name, { from, to }, { orTurned = false } = {}) {
  // Keep the constant the same, change every other letter, and see what the new constant would have to be.
  const fresh = '\\bigstar';
  const others = orderOf(from).filter((letter) => letter !== name);
  const wanted = [];
  for (const row of [[2, 3, 5, 7], [3, 7, 2, 5], [5, 2, 3, 11], [7, 5, 11, 3]]) {
    const numbers = new Map([[name, v.fromNumber(3)], ...others.map((letter, i) => [letter, v.fromNumber(row[i % row.length])])]);
    for (const { known } of solutions(from, [...others, name], numbers).found) {
      if (!v.equal(known.get(name) ?? v.fromNumber(0), v.fromNumber(3))) continue;
      const [relation] = to.relations;
      const values = relation.sides.map((side) => valueOf(side ? replaceLetter(side, name, fresh) : lastSide(from[0]), known));
      if (values.includes(null) || values.length !== 2) continue;
      wanted.push(rootsOf(v.subtract(...values).top, fresh).roots.map((root) => Math.abs(toNumber(root))));
    }
  }
  if (wanted.length < 3) return null;
  const same = wanted[0].filter((size) => wanted.every((sizes) => sizes.some((other) => Math.abs(other - size) <= 1e-9 * size)));
  return same.some((size) => orTurned || Math.abs(size - 3) > 1e-9);
}

/** Whether a sum of powers turns into another by up to three derivatives, each for any letter. */
function isPartial(before, after, letters) {
  if (!before || !after || !p.asRational(before.bottom) || !p.asRational(after.bottom) || !v.hasLetters(before) || letters.length > 4) return false;
  let list = [before];
  for (let order = 0; order < 3; order++) {
    list = list.flatMap((value) => letters.map((letter) => derivative(value, letter))).filter((value) => !v.isZero(value));
    if (list.some((value) => v.equal(value, after))) return true;
  }
  return false;
}
function derivative(value, letter) {
  const top = p.terms(value.top).reduce((sum, { c, m }) => {
    const power = p.powerOf(m, letter);
    const lower = m.map(([atom, n]) => [atom, atom === letter ? q.add(n, q.rational(-1n)) : n]);
    return power.n === 0n ? sum : p.add(sum, p.term(q.multiply(c, power), lower));
  }, new Map());
  return v.divide(v.fromPolynomial(top), v.fromPolynomial(value.bottom), () => {});
}

/** Whether `after` is the slope of `before`, or the slope of that. Judged at three places, by going a little to each side. */
function isSlope(before, after, letter, order = 1) {
  const others = [...lettersIn(before), ...lettersIn(after)];
  let tested = 0;
  for (const [top, bottom] of [[2n, 1n], [3n, 1n], [5n, 1n], [1n, 2n], [1n, 3n], [-2n, 1n], [7n, 1n], [20n, 1n]]) {
    if (tested === 3) break;
    const at = (n, d) => new Map([...others.map((name, i) => [name, v.fromNumber(3 + i)]), [letter, v.fromRational(q.add(q.rational(top, bottom), q.rational(n, d)))]]);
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
  // Too few places to tell, so don't rule it out.
  return tested > 1 || (tested === 0 && lettersIn(before).has(letter) && lettersIn(after).has(letter));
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

  if (isInverse(work, points) || answersEarlier(work)) return true;

  const [letter, ...others] = points[0].letters;
  if (!others.length) {
    // With one equation and one letter there is nothing left to choose: x^2=25, then x=5, is a slip.
    if (!free.size) return false;
    if (isInequality(to) && isLinear(letter, [...from, to])) return false;
  }
  const enough = free.size ? 3 : 1;
  if (rightForSomeSigns(work, points, enough)) {
    return true;
  }
  return regions(points[0].letters).some((isIn) => {
    const inside = points.filter(({ values }) => isIn((name) => toNumber(values.get(name))));
    return inside.length >= enough && holds(inside);
  });
}

/**
 * |x+3|, then =-x-3, is right below -3, and |x-2|+|x-5|, then =x-2+5-x, between 2 and 5. So beside an absolute value
 * or a root, a step is fine if it is right wherever the parts have the same signs.
 */
function rightForSomeSigns(work, points, enough) {
  const insides = insidesOf(work);
  if (insides.length === 0) {
    return false;
  }
  const { letters } = points[0];
  let places = [];
  if (letters.length === 1) {
    places = turningPlaces(work, letters[0]);
  }
  const groups = new Map();
  for (const { values, holds } of points) {
    const numbers = letters.map((name) => toNumber(values.get(name)));
    let signs = numbers.map(Math.sign);
    if (letters.length === 1) {
      signs = [places.filter((place) => numbers[0] > place).length];
      // Right on a turning place, both sides fit.
      if (places.includes(numbers[0])) {
        continue;
      }
    }
    // Between two places where |x|-2 turns, x may turn too, so both count. Null is a value that can't be worked out.
    const inner = insides.map((inside) => {
      const value = valueOf(inside, values);
      return value && Math.sign(toNumber(value));
    });
    // Right where x-y is zero says nothing about the numbers beside it.
    if (letters.length > 1 && inner.includes(0)) {
      continue;
    }
    const key = [...signs, ...inner].join();
    const group = groups.get(key) ?? { count: 0, holds: true };
    group.count += 1;
    group.holds &&= holds;
    groups.set(key, group);
  }
  return [...groups.values()].some((group) => group.holds && group.count >= enough);
}

/** (2x-1)(x+3)=0, then 2x-1=0, then x+3=0: the new line answers the first one, not the one above it. */
function answersEarlier({ from, earlier, to }) {
  if (to.continued || !isEquation(to)) {
    return false;
  }
  if (earlier.some((line) => isFactorOf(to, line))) {
    return true;
  }
  const { found, complete } = solutions([to], orderOf([to]));
  if (!complete || found.length === 0) {
    return false;
  }
  // `earlier` starts with the nearest line. The first case may have been worked out over a few lines, and those say
  // nothing about the second case. A condition such as x\ne0 asks nothing, so there is nothing to answer.
  // From 2x=6, x=-3 is a wrong sign, even if x^2=9 further up has that answer too.
  let last = earlier.length;
  if (isTurnedAnswer(from, to)) {
    last = 1;
  }
  for (let start = 0; start < last; start += 1) {
    const lines = earlier.slice(start);
    if (lines.some(isEquation) && found.every(({ known }) => lines.every((line) => isTrueFor(line, known)))) {
      return true;
    }
  }
  return false;
}
/** Whether the new line is x=-3 where the line before, not solved yet, gives x=3. */
function isTurnedAnswer(from, to) {
  const isSolved = (line) => line.relations[0].sides.some((side) => side && withoutBrackets(side).type === 'letter');
  if (from.length > 1 || to.letters.size !== 1 || isSolved(from[0]) || !isSolved(to)) {
    return false;
  }
  const [name] = to.letters;
  const [right, written] = [from, [to]].map((lines) => solutions(lines, orderOf(lines)).found.map(({ known }) => known.get(name)));
  if (right.length !== 1 || written.length !== 1 || !right[0] || !written[0]) {
    return false;
  }
  return v.isZero(v.add(right[0], written[0]));
}

/** 2^x-4=0, or 2^x=4, comes from (2^x-1)(2^x-4)=0. The checker can't solve for x here, so this looks at what is written. */
function isFactorOf(line, product) {
  if ([line, product].some(({ relations }) => relations.length > 1 || relations[0].sides.length !== 2)) {
    return false;
  }
  const [a, b] = [line, product].map(({ relations }) => relations[0].sides);
  const [end, right] = [b[1], a[1]].map((side) => valueOf(side));
  if (!end || !v.isZero(end) || !right) {
    return false;
  }
  let wanted = text(a[0], line);
  if (!v.isZero(right)) {
    wanted += `-${text(a[1], line)}`;
  }
  const factors = factorsAbove(b[0]);
  return factors.length > 1 && factors.some((factor) => text(factor, product) === wanted);
}
/** Whether a line is true for these values, whatever any letters in them are. */
function isTrueFor(line, known) {
  const worked = workOut(line, known);
  if (worked) {
    return worked.true;
  }
  const truths = line.relations.map(({ sides, signs }) => {
    const values = sides.map((side) => side && valueOf(side, known));
    return !values.includes(null) && signs.every((sign, i) => sign === '=' && v.equal(values[i], values[i + 1]));
  });
  if (line.every) {
    return truths.every(Boolean);
  }
  return truths.some(Boolean);
}

/**
 * Whether an equation from elsewhere on the page was put in: with x^2=x+1, x^3 may become x(x+1). That is so if what
 * changed is a multiple of the equation's own gap, x^2-x-1, which is zero.
 */
export function usesEquation({ from, to }, equation) {
  const isNamed = from[0].name !== null && from[0].name === to.name;
  if (from.length > 1 || to.relations.length > 1 || equation.relations.length > 1 || !(to.continued || isNamed)) {
    return false;
  }
  const { sides } = equation.relations[0];
  if (sides.length !== 2 || !isEquation(equation)) {
    return false;
  }
  // I may be the identity matrix, which behaves like 1.
  const letters = [...lettersOfAll([...from, to, equation])];
  const known = new Map();
  if (letters.filter((name) => /^[A-Z]/.test(name)).length > 1 && letters.includes('I')) {
    known.set('I', v.fromNumber(1));
  }
  const gapOf = (a, b) => {
    const values = [a, b].map((side) => valueOf(side, known));
    if (values.includes(null)) {
      return null;
    }
    return v.subtract(...values);
  };
  const zero = gapOf(...sides);
  if (!zero || !v.hasLetters(zero)) {
    return false;
  }
  // x-3=0 is only used to make something zero, and then there is less x. (x-3)^2, then =x^2-9, is a slip.
  const [name] = equation.letters;
  const isPlainZero = equation.letters.size === 1 && degreeOf(zero, name) === 1 && sides.some((side) => valueOf(side) && v.isZero(valueOf(side)));
  if (isPlainZero && degreeOf(valueOf(lastSide(to)), name) >= degreeOf(valueOf(lastSide(from[0])), name)) {
    return false;
  }
  return to.relations[0].sides.slice(1).every((side) => {
    const change = gapOf(lastSide(from[0]), side);
    return change !== null && (v.isZero(change) || letters.some((letter) => isMultiple(change.top, zero.top, letter)));
  });
}
/** The highest power of a letter above the fraction line, or 0 if nobody can tell. */
function degreeOf(value, letter) {
  const parts = value && coefficients(value.top, letter);
  if (!parts || parts.size === 0) {
    return 0;
  }
  return degree(parts);
}

/** Whether one polynomial is another one times something, by long division in one letter. */
function isMultiple(whole, part, letter) {
  const divisor = coefficients(part, letter);
  let rest = coefficients(whole, letter);
  if (!divisor || !rest) {
    return false;
  }
  const size = degree(divisor);
  if (size < 1 || degree(rest) > 12) {
    return false;
  }
  while (rest.size > 0 && degree(rest) >= size) {
    const top = degree(rest);
    const times = v.divide(rest.get(top), divisor.get(size), () => {});
    const next = new Map(rest);
    for (const [power, value] of divisor) {
      const at = power + top - size;
      const left = v.subtract(next.get(at) ?? v.fromNumber(0), v.multiply(times, value));
      if (v.isZero(left)) {
        next.delete(at);
      } else {
        next.set(at, left);
      }
    }
    // The first term always goes. If not, something can't be simplified, and nobody can tell.
    if (next.has(top)) {
      return false;
    }
    rest = next;
  }
  return rest.size === 0;
}

/** Swapping x and y finds the inverse of a function. The writer may tidy up in the same step. */
function isInverse({ from, to }, points) {
  if (from.length > 1 || to.continued) return false;
  const letters = [...to.letters];
  return letters.some((a, i) =>
    letters.slice(i + 1).some((b) => {
      // Among three letters or more, only x and y get swapped. F=ma, then a=Fm, is a slip.
      if (letters.length > 2 && ![a, b].some((name) => /^[xy]$/.test(name))) return false;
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
export const looksNew = (work, { alike }) =>
  work.from.length === 1 && !work.from[0].every && !work.to.continued && work.to.letters.size > 1 && !alike && !rearranges(work);

/** F=ma, then a=Fm: the same three letters in a formula, with another one alone. That is no new equation. */
function rearranges({ from: [before], to }) {
  if (text(sidesOf(before)[0], before) === text(sidesOf(to)[0], to)) return false;
  const [{ sides }, ...more] = to.relations;
  const alone = sides[0].type === 'power' ? sides[0].base : sides[0];
  if (more.length || to.letters.size < 3 || alone.type !== 'letter' || before.name === alone.name) return false;
  return allNodes(before).some(({ type, left, right }) => /^(?:multiply|divide)$/.test(type) && lettersIn(right).size && (type === 'divide' || lettersIn(left).size));
}
