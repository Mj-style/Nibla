// Reads one line of work for the checker: x=3\lor x=-2, a system, or =2x+6.
import { Problem } from '../problem.mjs';
import { lettersIn, read } from '../read.mjs';

// Real math that hints can't be proved with yet, or that the reader would take for something simpler.
// \times could be a cross product, and & only lines things up.
const notYet = /\\times|\\approx|\\mp|\\begin\{(?!cases\})|(?<!\\)&|\\(?:text|det)|'/;
// y(x+1) is likely a function, O(x^2) stands for small terms left out, and j may be the square root of -1.
const notNumbers = /(?<![a-zA-Z\\]|\\[a-zA-Z]*)(?:y\s*(?:\\left\s*)?[([]|[Oj](?![a-zA-Z]))|(?<=[a-zA-Z])(?<!\\[a-zA-Z]*)(?:y\s*(?:\\left\s*)?[([]|j)/;
const functionName = /^\s*([a-zA-Z]\([a-z]\))\s*(?==)/;

/**
 * { latex, every, relations, isExpression, continued, name, letters }
 *
 * `relations` holds { sides, signs }, where a side is a tree from read.mjs. `every` is true
 * when all of them must hold, as in a system. `name` is y in y=2x+3. The first side is null
 * in a line that carries on from the one before. An expression has no relation at all. Throws a Problem if it can't be read.
 */
export function readLine(latex) {
  const called = latex.match(functionName)?.[0].length ?? 0;
  if (notYet.test(latex) || notNumbers.test(latex.slice(called))) throw new Problem('unsupported', 'not checked yet');
  const every = /^\s*\\begin\{cases\}/.test(latex);
  const relations = every ? read(latex).map(({ sides, signs }) => ({ sides, signs })) : choices(latex).map(readRelation);
  if (relations.some(({ sides }) => sides.at(-1) === null)) throw new Problem('unreadable', 'unfinished');
  const [{ sides, signs }] = relations;
  const continued = sides[0] === null;
  if (relations.some((r) => (r.signs.length === 0) !== (signs.length === 0) || (r.sides[0] === null) !== continued)) {
    throw new Problem('unreadable', 'a mix of equations and expressions');
  }
  if (every && (continued || !signs.length)) throw new Problem('unreadable', 'not a system of equations');
  const named = relations.length === 1 && signs.length > 0 && signs.every((s) => s === '=') && sides[0]?.type === 'letter';
  return {
    latex,
    every,
    relations,
    isExpression: signs.length === 0,
    continued,
    name: named ? sides[0].name : null,
    letters: new Set(relations.flatMap((r) => r.sides.flatMap((side) => [...lettersIn(side)]))),
  };
}

/** The parts of a line of which one must be true. Spaces keep every symbol in its place. */
function choices(latex) {
  const parts = [];
  let start = 0;
  for (const { index, 0: or } of latex.matchAll(/\\lor(?![a-zA-Z])/g)) {
    parts.push([start, index]);
    start = index + or.length;
  }
  parts.push([start, latex.length]);
  return parts.flatMap(([from, to]) => {
    const part = ' '.repeat(from) + latex.slice(from, to);
    const signs = part.match(/\\pm(?![a-zA-Z])/g)?.length ?? 0;
    // Nobody can tell whether two of them go together.
    if (signs > 1) throw new Problem('ambiguous', 'more than one plus-or-minus');
    return signs ? ['+', '-'].map((sign) => part.replace(/\\pm(?![a-zA-Z])/, `${sign}  `)) : [part];
  });
}

function readRelation(latex) {
  // The reader refuses f(x), because it could be a product. At the start of a definition it can't be.
  const called = latex.match(functionName);
  const [line] = read(called ? ' '.repeat(called[0].length) + latex.slice(called[0].length) : latex);
  if (line.sides === undefined) throw new Problem('unreadable', 'a system inside a line');
  if (!called) return { sides: line.sides, signs: line.signs };
  const at = [latex.indexOf(called[1]), called[0].trimEnd().length];
  return { sides: [{ type: 'letter', at, name: called[1] }, ...line.sides.slice(1)], signs: line.signs };
}

/** Every node of a tree, the outermost first. */
export function* nodes(tree) {
  if (tree === null || typeof tree !== 'object') return;
  if (tree.type) yield tree;
  for (const part of Object.values(tree)) yield* nodes(part);
}
export const sidesOf = (line) => line.relations.flatMap(({ sides }) => sides.filter(Boolean));
export const allNodes = (line) => sidesOf(line).flatMap((side) => [...nodes(side)]);

/** What is inside any brackets around a tree. */
export const withoutBrackets = (tree) => (tree.type === 'group' ? withoutBrackets(tree.inside) : tree);

/**
 * The terms of a sum, as { node, negative, operator }. `operator` is where its plus or minus
 * is in the LaTeX, or null for a first term without one.
 */
export function termsOf(tree, latex) {
  if (tree.type === 'add' || tree.type === 'subtract') {
    const gap = latex.slice(tree.left.at[1], tree.right.at[0]);
    const at = tree.left.at[1] + gap.indexOf(tree.type === 'add' ? '+' : '-');
    return [...termsOf(tree.left, latex), { node: tree.right, negative: tree.type === 'subtract', operator: at }];
  }
  if (tree.type === 'negate') return [{ node: tree.inside, negative: true, operator: tree.at[0] }];
  return [{ node: tree, negative: false, operator: null }];
}

/** The last side of a line, which a line starting with = carries on from. */
export const lastSide = (line) => line.relations.at(-1).sides.at(-1);
export const isEquation = (line) => line.relations.every(({ signs }) => signs.length > 0 && signs.every((sign) => sign === '='));
export const isInequality = (line) => line.relations.every(({ signs }) => signs.length > 0 && signs.every((sign) => /[<>]/.test(sign)));
export const lettersOfAll = (lines) => new Set(lines.flatMap((line) => [...line.letters]));
