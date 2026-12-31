// Tries a step with numbers put in for its letters.
//
// Each try gives a point: { values, holds, proof, letters, small }. `holds` says whether the new
// line is true there, or misses only by rounding. Numbers that don't make every old line true,
// or that leave a line without a value, give no point.
import * as q from '../rational.mjs';
import { lettersIn } from '../read.mjs';
import * as v from '../value.mjs';
import { write } from '../write.mjs';
import { allNodes, isEquation, isInequality, lastSide, lettersOfAll, nodes, sidesOf, withoutBrackets } from './line.mjs';
import { toNumber, valueOf, workOut } from './numbers.mjs';
import { rootsOf, solve } from './solve.mjs';

export const fraction = (n, d) => v.fromRational(q.rational(BigInt(n), BigInt(d)));

// What to try for letters that can be anything: small, below 1, negative, mixed and big numbers.
// Together they show whether a step is right in some part of the number line.
const rows = [
  [2, 3, 5, 7, 11, 13],
  [3, 5, 2, 11, 7, 4],
  [5, 2, 7, 3, 13, 11],
  [7, 11, 3, 2, 5, 9],
  [11, 4, 13, 5, 2, 3],
  [[1, 2], [1, 3], [3, 4], [2, 5], [1, 5], [2, 7]],
  [[1, 5], [2, 3], [1, 7], [3, 5], [1, 4], [5, 7]],
  [[2, 3], [1, 4], [2, 5], [1, 6], [3, 7], [4, 5]],
  [-2, -3, -5, -7, -11, -13],
  [-7, -5, -2, -3, -4, -9],
  [-4, -9, -3, -11, -2, -5],
  [2, -3, 7, -5, 11, -13],
  [-3, 2, -5, 7, -11, 4],
  [101, 83, 127, 71, 97, 113],
  [89, 131, 73, 103, 79, 109],
  [137, 107, 149, 139, 151, 163],
].map((row) => row.map((n) => (Array.isArray(n) ? fraction(...n) : v.fromNumber(n))));

/** The letters in some lines, with `first` in front. */
export const orderOf = (lines, first) => [...new Set([...(first ? [first] : []), ...lettersOfAll(lines)])];

const mostWays = 16;
/** Every way to make some equations true. x=3\lor x=-2 has two. */
export function solutions(lines, order, numbers) {
  let ways = [[]];
  for (const line of lines) {
    const pairs = line.relations.map(({ sides, signs }) => signs.flatMap((sign, i) => (sign === '=' && sides[i] ? [[sides[i], sides[i + 1]]] : [])));
    const choices = line.every ? [pairs.flat()] : pairs;
    if (ways.length * choices.length > mostWays) return { found: [], complete: false };
    ways = ways.flatMap((way) => choices.map((choice) => [...way, ...choice]));
  }
  const answers = ways.map((way) => solve(way, order, numbers));
  return { found: answers.flatMap(({ found }) => found), complete: answers.every(({ complete }) => complete) };
}

/**
 * { points, groups, free }. `groups` has the points found by solving for each letter in turn,
 * and `free` the letters that could be anything.
 */
export function pointsFor(work) {
  const { from, earlier, to } = work;
  const given = [...from, ...earlier];
  const letters = orderOf(given);
  const hasAny = (test) => [...given, to].some((line) => sidesOf(line).some((side) => [...nodes(side)].some(test)));
  const before = new Set();
  for (const line of work.from) {
    for (const node of allNodes(line)) {
      if (node.type === 'number') {
        before.add(node.text);
      }
    }
  }
  const context = { ...work, letters, rounded: { decimals: hasAny(isDecimal), powers: hasAny(isBigPowerOfTen), before } };
  // I may be the identity matrix, which behaves like 1.
  const identity = letters.includes('I') && letters.filter((name) => /^[A-Z]/.test(name)).length > 1;
  const numbersFor = (order, row) => new Map(order.map((name, i) => [name, identity && name === 'I' ? v.fromNumber(1) : row[i % row.length]]));

  if (given.some(isInequality) && !given.some((line) => !line.isExpression && isEquation(line) && !line.continued)) {
    const tries = letters.length === 1 ? nearEdges(context) : rows.map((row) => numbersFor(letters, row));
    const points = tries.map((values) => tryOut(context, values)).filter(Boolean);
    return { points, groups: [points], free: new Set(letters) };
  }
  const all = [...rows, ...rowsForSigns(work, letters)];
  const targets = letters.filter((name) => !(identity && name === 'I'));
  const free = new Set();
  const groups = (targets.length ? targets : [undefined]).map((target) => {
    const order = orderOf(given, target);
    const points = [];
    for (const row of all) {
      const { found } = solutions(given, order, numbersFor(order, row));
      for (const { known, free: open } of found) {
        const point = tryOut(context, known, open.length > 0);
        if (point) points.push(point);
        for (const letter of open) free.add(letter);
      }
      // Without a letter to choose, other rows would give the same points again.
      if (found.every((solution) => !solution.free.length)) break;
    }
    return points;
  });
  return { points: groups.flat(), groups, free };
}

/** What is inside each absolute value and each root. Whether it is positive decides what they come to. */
export function insidesOf({ from, to }) {
  const found = [];
  for (const line of [...from, to]) {
    for (const side of sidesOf(line)) {
      for (const node of nodes(side)) {
        if (node.type === 'absolute' || node.type === 'root') {
          found.push(node.inside);
        }
      }
    }
  }
  return found;
}

/** Where what is inside an absolute value or a root turns from positive to negative, for a step with one letter. */
export function turningPlaces(work, letter) {
  const places = new Set();
  for (const inside of insidesOf(work)) {
    const value = valueOf(inside);
    if (!value) {
      continue;
    }
    for (const root of rootsOf(value.top, letter).roots) {
      const place = toNumber(root);
      if (Number.isFinite(place)) {
        places.add(place);
      }
    }
  }
  return [...places].sort((a, b) => a - b);
}

/** More numbers to try beside an absolute value or a root: between its turning places, or with every mix of signs. */
function rowsForSigns(work, letters) {
  if (insidesOf(work).length === 0) {
    return [];
  }
  if (letters.length === 1) {
    const places = turningPlaces(work, letters[0]);
    if (places.length === 0 || places.length > 4) {
      return [];
    }
    const near = (number) => [fraction(Math.round(number * 64), 64)];
    const found = [];
    // |x|-10 inside another absolute value turns further out than x does.
    for (const step of [1, 2, 5, 15, 40, 99]) {
      found.push(near(places[0] - step), near(places.at(-1) + step));
    }
    for (let i = 1; i < places.length; i += 1) {
      for (const part of [0.25, 0.5, 0.75]) {
        found.push(near(places[i - 1] + part * (places[i] - places[i - 1])));
      }
    }
    return found;
  }
  if (letters.length > 3) {
    return [];
  }
  const found = [];
  // Far enough out for x+3 to be negative too. No two are the same, because then x-y would be zero.
  for (const sizes of [[15, 22, 31], [27, 16, 20], [33, 45, 17]]) {
    found.push(letters.map((_, i) => v.fromNumber(-sizes[i])));
  }
  for (let signs = 1; signs < 2 ** letters.length; signs += 1) {
    for (const sizes of [[2, 3, 5], [7, 4, 3], [3, 11, 2]]) {
      const row = [];
      for (const i of letters.keys()) {
        let size = sizes[i];
        if ((signs >> i) % 2 === 1) {
          size = -size;
        }
        row.push(v.fromNumber(size));
      }
      found.push(row);
    }
  }
  return found;
}

/** Numbers on both sides of every place where an inequality with one letter may change. */
function nearEdges({ from, earlier, to, letters: [letter] }) {
  const whole = [...Array(31).keys()].flatMap((n) => (n ? [n, -n] : [0]));
  const edges = [...from, ...earlier, to].flatMap(({ relations }) =>
    relations.flatMap(({ sides }) =>
      sides.slice(1).flatMap((side, i) => {
        const [a, b] = [sides[i] && valueOf(sides[i]), valueOf(side)];
        return a && b ? rootsOf(v.subtract(a, b).top, letter).roots.filter(v.asRational) : [];
      }),
    ),
  );
  const steps = [v.fromNumber(1), v.fromNumber(-1), fraction(1, 10), fraction(-1, 10)];
  const near = edges.flatMap((edge) => steps.map((gap) => v.add(edge, gap)));
  return [...[...whole, 100, -100, 1000, -1000].map(v.fromNumber), ...near, ...edges].map((value) => new Map([[letter, value]]));
}

/** What a line that starts with = carries on from is taken as true, so it begins with its own second side. */
export const startOf = (line, values) => (line.continued ? valueOf(line.relations[0].sides[1], values) : null);

function tryOut(context, values, chosen = false) {
  const { from, earlier, beside, assuming, to, letters, rounded } = context;
  if ([...values.values()].some(v.hasLetters) || letters.some((letter) => !values.has(letter))) return null;
  // When letters can be anything, people take for granted that none of them is zero.
  if (chosen && letters.length > 1 && letters.some((letter) => v.isZero(values.get(letter)))) return null;
  const before = from.map((line) => workOut(line, values, startOf(line, values)));
  const above = earlier.map((line) => workOut(line, values));
  if ([...before, ...above, ...assuming.map((line) => workOut(line, values))].some((worked) => !worked?.true)) return null;
  const borrowed = before[0].last;
  const after = workOut(to, values, borrowed);
  if (!after) return null;
  const others = beside.map((line) => workOut(line, values, borrowed));
  const fits = (line, worked) => worked.true || isClose(line, worked, values, lastSide(from[0]), rounded);
  const point = { values, holds: fits(to, after), letters };
  // Another line may cover these numbers, or may be one we can't work out.
  point.covered = others.some((worked, i) => !worked || fits(beside[i], worked));
  if (point.holds || point.covered) return point;
  const written = (lines) => lines.map(({ sides }) => sides.map((side) => side.map(write)));
  point.proof = {
    values: Object.fromEntries(letters.map((letter) => [letter, write(values.get(letter))])),
    from: written(before),
    ...(above.length && { earlier: written(above) }),
    ...(others.length && { beside: written(others) }),
    to: written([after])[0],
  };
  return point;
}

// ---- Rounding ----

const isDecimal = ({ type, text }) => type === 'number' && text.includes('.');

/** Whether a line only misses because of rounding. */
function isClose(line, { sides }, values, before, rounded) {
  const close = line.relations.map((relation, i) => {
    const trees = relation.sides.map((side) => side ?? before);
    return relation.signs.every((_, j) => {
      const [a, b] = [sides[i][j], sides[i][j + 1]];
      if (v.equal(a, b)) return true;
      const pair = [trees[j], trees[j + 1]];
      return isRounding(pair, [toNumber(a), toNumber(b)], pair.map((tree) => sizeOf(tree, values)), rounded);
    });
  });
  return line.every ? close.every(Boolean) : close.some(Boolean);
}

function isRounding(trees, numbers, sizes, { decimals, powers, before }) {
  const gap = Math.abs(numbers[0] - numbers[1]);
  // Can't tell how far apart they are, so don't hold it against the writer.
  if (Number.isNaN(gap)) return true;
  // 2^{64}, then =18446744073709552000, is all that a calculator shows.
  if (gap === 0 && trees.some(lastPlace)) return true;
  const size = Math.max(...sizes);
  // 3\cdot10^8\cdot2, then =599600000: the page has a rounded constant, and the calculator has the full one.
  if (powers && gap <= 0.02 * size) return true;
  // 6\cdot10^8, or 69000 for 69104: nobody writes so many zeros by chance. But 45000-2000=44000 had room for 43000.
  const isRound = (tree, i) => lastPlace(tree) >= 1000 && !Number.isInteger(numbers[1 - i] / lastPlace(tree));
  if (trees.some((tree, i) => isRound(tree, i) || isPowerOfTen(tree)) && gap <= 0.05 * size) return true;
  // 0.6 for 0.2+0.3: there was room to write 0.5 exactly, so this isn't rounding.
  const hadRoom = [0, 1].some((i) => {
    const shifted = numbers[1 - i] / lastPlace(trees[i]);
    return Math.abs(shifted - Math.round(shifted)) < 1e-9;
  });
  if (hadRoom && gap > 0.02 * size) return false;
  if (decimals && gap <= 0.15 * size) return true;
  // 1520 for 37\cdot41: rounded the right way, with at least two figures left. But 100 for 98 only looks round.
  // From x-2=250, x+2=250 kept the 250, so nobody rounded to it.
  const isWholeRounded = (tree, i) => {
    const place = lastPlace(tree);
    if (before.has(plainText(tree)) || place < 10 || !/[1-9]\d*[1-9]0+$/.test(plainText(tree)) || Number.isInteger(numbers[1 - i] / place)) {
      return false;
    }
    // Half goes up: 135 gives 140, and never 130.
    if (gap === place / 2) {
      return Math.abs(numbers[i]) > Math.abs(numbers[1 - i]);
    }
    return gap < place / 2;
  };
  if (trees.some(isWholeRounded)) {
    return true;
  }
  // 4190 for 4188.79: right to the last digit that was written.
  const within = (place) => gap < (place > 1 ? Math.min(place, 0.05 * size) : place);
  if ([0, 1].some((i) => within(lastPlace(trees[i])) && !Number.isInteger(numbers[1 - i]))) return true;
  // 314r^2 for 100\pi r^2, where the one has to be rounded and the other is.
  const [a, b] = trees.map((tree) => [...nodes(tree)].some(({ type }) => /^(?:constant|root|divide)$/.test(type)));
  if (trees.some((tree) => /^(?:add|subtract)$/.test(withoutBrackets(tree).type))) return false;
  return a !== b ? gap <= 0.02 * size : a && b && trees.some(isTwentyTwoSevenths) && gap <= 0.02 * size;
}
const isTwentyTwoSevenths = (tree) => [...nodes(tree)].some(({ type, left, right }) => type === 'divide' && left.text === '22' && right.text === '7');

/** 10^8, 10^{-3} or 6\cdot10^3, as in a constant of physics. 10^2 is only a square. */
const isBigPowerOfTen = (node) => sizeOfPower(node) > 3 || (isPowerOfTen(node) && sizeOfPower(node.right) > 2);
const sizeOfPower = ({ type, base, exponent }) => {
  if (type !== 'power' || base.text !== '10') return 0;
  return exponent.type === 'negate' ? Infinity : Number(exponent.text);
};
const isPowerOfTen = (tree) => tree.type === 'multiply' && lettersIn(tree).size === 0 && tree.left.type === 'number' && tree.right.type === 'power' && tree.right.base.text === '10';

/** What one more in the last digit of a plain number is worth: 10 for 4190, and 0.01 for 3.56. */
function lastPlace(tree) {
  const { type, inside, text } = withoutBrackets(tree);
  if (type === 'negate') return lastPlace(inside);
  if (type !== 'number') return 0;
  return text.includes('.') ? 10 ** -text.split('.')[1].length : 10 ** text.match(/0*$/)[0].length;
}

/** The text of a plain number, without its sign or brackets. */
function plainText(tree) {
  const { type, inside, text } = withoutBrackets(tree);
  if (type === 'negate') {
    return plainText(inside);
  }
  return text ?? '';
}

/** How big the numbers inside a side get. 100-99 has size 199, not 1. */
function sizeOf(tree, values) {
  const node = withoutBrackets(tree);
  const inner = (part) => sizeOf(part, values);
  if (node.type === 'negate') return inner(node.inside);
  if (node.type === 'add' || node.type === 'subtract') return inner(node.left) + inner(node.right);
  if (node.type === 'multiply') return inner(node.left) * inner(node.right);
  const value = valueOf(node, values);
  return value ? Math.abs(toNumber(value)) : NaN;
}
