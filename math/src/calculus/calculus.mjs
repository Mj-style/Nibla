// Works out lines with functions, derivatives and integrals in them.
//
// Compute Engine finds an answer, we write it, read it back, and check it with our own numbers.
import { Problem } from '../problem.mjs';
import { read, lettersIn } from '../read.mjs';
import { evaluate } from '../evaluate.mjs';
import { write as writeValue } from '../write.mjs';
import * as v from '../value.mjs';
import * as q from '../rational.mjs';
import { fromFraction } from '../decimal.mjs';
import * as t from './tree.mjs';
import * as engine from './engine.mjs';
import * as check from './check.mjs';
import { differentiate } from './differentiate.mjs';
import { areaUnder } from './quadrature.mjs';
import * as waves from './waves.mjs';
import { tidy } from './tidy.mjs';
import { workOut } from './numbers.mjs';
import { write } from './write.mjs';

const isCalculus = (node) => node.type === 'derivative' || node.type === 'integral';
export const needsCalculus = (tree) => {
  for (const node of t.nodes(tree)) if (node.type === 'function' || isCalculus(node)) return true;
  return false;
};

/** What the answers so far take for granted, as LaTeX. */
class Conditions {
  found = new Set();
  add(left, sign) {
    this.found.add(`${write(left)}${sign}0`);
  }
  /** Everything the question needs that its answer doesn't show, and what the answer needs from other letters. */
  collect(question, answer, { positive, samples }, x = null, gaps = true) {
    const signs = { '!=': '\\ne', '>': '>', '>=': '\\ge' };
    positive.forEach((name) => this.add(t.letter(name), '>'));
    for (const { left, sign } of check.hiddenNeeds(question, answer, samples, gaps)) this.add(left, signs[sign]);
    const known = new Set(check.needs(question).map(({ left, sign }) => write(left) + sign));
    for (const { left, sign } of check.needs(answer)) {
      const isNew = !known.has(write(left) + sign) && !positive.includes(left.name);
      if (sign === '!=' && isNew && lettersIn(left).size && (!x || !t.has(left, x))) this.add(left, '\\ne');
    }
  }
}

/** An answer with its common factors canceled by the rest of the calculator, or null if it has anything but plain fractions. */
function canceled(tree) {
  const value = plainValue(tree);
  return value && read(writeValue(value))[0].sides[0];
}

/**
 * Picks the shortest way to write an answer that passes `test`, which gets it after it has been
 * written and read back. If our own reader finds the short way unclear, every multiplication gets a dot.
 */
function settle(answers, test) {
  // Canceling also multiplies brackets out, so it has to make the answer clearly shorter.
  const tidied = [...answers.map((tree) => [tree, 1]), ...answers.map((tree) => [canceled(tree), 1.5]).filter(([tree]) => tree)];
  const ways = [false, true].flatMap((spell) =>
    tidied
      .map(([tree, handicap]) => ({ latex: write(tidy(tree), spell), handicap }))
      .sort((a, b) => a.latex.length * a.handicap - b.latex.length * b.handicap)
      .map(({ latex }) => latex),
  );
  let refused;
  for (const latex of new Set(ways)) {
    try {
      const [{ sides }] = read(latex, { calculus: true });
      return { ...test(sides[0]), tree: sides[0] };
    } catch (error) {
      if (!(error instanceof Problem)) throw error;
      refused = error;
    }
  }
  throw new Problem('unsupported', refused.message);
}

// Letters that could change along with x, so that d/dx of y isn't simply 0.
const mayFollow = (name, x) => name !== x && (x === 't' ? /^(?:[hrsu-zNPQSV]|\\theta)$/ : /^[u-z]$/).test(name);

function derivative(node, conditions) {
  const { variable, order } = node;
  if ([...lettersIn(node.inside)].some((name) => mayFollow(name, variable))) {
    throw new Problem('ambiguous', `another letter could depend on ${variable}`, node.at);
  }
  // One at a time, so that each is checked against the one before it.
  let inside = node.inside;
  for (let i = 0; i < order; i++) {
    const expected = differentiate(inside, variable);
    const answers = [
      ...answersFrom(() => engine.derivative({ inside, variable, order: 1 })),
      // Going straight there from the start often gives something shorter.
      ...(i > 0 ? answersFrom(() => engine.derivative({ inside: node.inside, variable, order: i + 1 })) : []),
    ];
    if (!answers.length) answers.push(...answersFrom(() => engine.simplified(expected)), expected);
    const checked = settle(answers, (tree) => check.checkEqual(expected, tree, variable));
    conditions.collect(inside, checked.tree, checked, variable);
    inside = checked.tree;
  }
  return inside;
}

/** The answers that `ask` comes up with, or none if it can't. */
function answersFrom(ask) {
  try {
    return ask().answers ?? [];
  } catch (error) {
    if (error instanceof Problem) return [];
    throw error;
  }
}

const isWave = (tree) => {
  const all = [...t.nodes(tree)];
  return all.some(({ type, base }) => type === 'power' && base.name === 'e') && all.some(({ name }) => name === 'sin' || name === 'cos');
};
/** Antiderivatives, from our own method and from Compute Engine. */
function antiderivatives(node) {
  const bySelf = () => answersFrom(() => ({ answers: [waves.integral(node)] }));
  // Compute Engine can take seconds to give up on e^{2x}sin(3x), so it isn't asked if we have an answer.
  const quick = isWave(node.inside) ? bySelf() : [];
  if (quick.length) return quick;
  const found = answersFrom(() => engine.integral({ ...node, from: null, to: null }));
  return found.length ? found : bySelf();
}

function indefinite({ inside, variable }, conditions) {
  const answers = antiderivatives({ inside, variable });
  if (!answers.length) throw new Problem('unsupported', 'no integral found');
  const checked = settle(answers, (tree) => {
    const result = check.checkEqual(inside, differentiate(tree, variable), variable);
    // The slope of ln(x) and of ln|x| are written the same, but only one exists below 0.
    if (result.samples.some((letters) => Number.isFinite(workOut(inside, letters).value) && !Number.isFinite(workOut(tree, letters).value) && !result.positive.some((name) => letters[name] < 0))) {
      throw new Problem('unsupported', 'the integral misses part of the line');
    }
    return result;
  });
  // A single missing point, such as the edge of 1/sqrt(x), makes no difference to an integral.
  conditions.collect(inside, checked.tree, checked, variable, false);
  return checked.tree;
}

const othersIn = ({ inside, variable, from, to }) => [...lettersIn([inside, from, to])].filter((name) => name !== variable);

function askForIntegral(node) {
  try {
    return engine.integral(node);
  } catch (error) {
    if (error instanceof Problem) return {};
    throw error;
  }
}

/** F(b) - F(a), which checkArea turns down if F jumps in between. */
function betweenLimits({ inside, variable, from, to }) {
  return antiderivatives({ inside, variable }).flatMap((tree) => {
    const at = (limit) => t.rewrite(tree, (node) => (node.type === 'letter' && node.name === variable ? limit : node));
    const difference = t.subtract(at(to), at(from));
    const simple = answersFrom(() => engine.simplified(difference));
    return simple.length ? simple : [difference];
  });
}

function definite(node, conditions) {
  const { inside, variable, from, to } = node;
  if (t.has(from, variable) || t.has(to, variable)) throw new Problem('ambiguous', `${variable} is in the limits and inside`, node.at);
  const letters = lettersIn([from, to]);
  if (letters.size && check.needs(inside).some(({ left }) => t.has(left, variable))) {
    // Whether 1/x breaks between a and b depends on a and b.
    throw new Problem('unsupported', 'limits that are letters, with something that can break between them', node.at);
  }
  const isFinite = from.type !== 'infinity' && to.type !== 'infinity';
  let answers = isFinite && isWave(inside) ? betweenLimits(node) : [];
  if (!answers.length) {
    const found = askForIntegral(node);
    // Only say that there is no value if our own numbers don't settle either.
    if (found.endless && !othersIn(node).length && !check.area(node)) throw new Problem('undefined', 'this area has no end', node.at);
    answers = found.answers ?? (isFinite ? betweenLimits(node) : []);
  }
  if (!answers.length) throw new Problem('unsupported', 'no integral found', node.at);
  const checked = settle(answers, (tree) => check.checkArea(node, tree));
  conditions.collect(t.zero, checked.tree, checked);
  return checked.tree;
}

/** Replaces every derivative and integral in a tree with its answer, from the inside out. */
class Resolver {
  conditions = new Conditions();
  addsConstant = false;

  /** `free` is whether a + C here would still be a + C at the end. */
  resolve(node, free = true) {
    if (node.type === 'matrix' || node.type === 'determinant' || node.type === 'transpose') throw new Problem('unsupported', 'calculus with matrices', node.at);
    try {
      if (node.type === 'derivative') {
        const before = this.addsConstant;
        const inside = this.resolve(node.inside);
        this.addsConstant = before; // the derivative of C is 0
        return derivative({ ...node, inside }, this.conditions);
      }
      if (node.type === 'integral') {
        const solved = t.mapParts(node, (part) => this.resolve(part, false));
        if (node.from) return definite(solved, this.conditions);
        if (!free) throw new Problem('unsupported', 'the + C would change along with something else');
        this.addsConstant = true;
        return indefinite(solved, this.conditions);
      }
    } catch (error) {
      if (error instanceof Problem) error.at ??= node.at;
      throw error;
    }
    const still = { group: () => true, negate: () => true, add: () => true, subtract: () => true };
    still.multiply = (part) => !lettersIn(part === node.left ? node.right : node.left).size;
    still.divide = (part) => part === node.left && !lettersIn(node.right).size;
    return t.mapParts(node, (part) => this.resolve(part, free && Boolean(still[node.type]?.(part))));
  }
}

/** The letter to try the most numbers for. */
function mainLetter(tree) {
  const letters = [...lettersIn(tree)].sort();
  return letters.includes('x') ? 'x' : letters.at(-1) ?? null;
}

/** Tidies up a line whose derivatives and integrals are already worked out. */
function combine(tree, conditions) {
  if (!lettersIn(tree).size) {
    const problem = check.whyNothing(tree);
    if (problem) throw new Problem(problem, 'no value', tree.at);
  }
  const x = mainLetter(tree);
  const test = (answer) => check.checkEqual(tree, answer, x);
  let checked;
  try {
    const answer = engine.simplified(tree);
    if (answer.endless) throw new Problem('unsupported', 'nothing simpler');
    checked = settle(answer.answers, test);
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    checked = settle([tree], test);
  }
  conditions.collect(tree, checked.tree, checked, x);
  return checked.tree;
}

const digits = 10;
/** A decimal for an answer without letters, or null if it can't be sure of ten digits. */
function decimalOf(tree) {
  if (lettersIn(tree).size) return null;
  const { value, error } = workOut(tree);
  if (!Number.isFinite(value) || value === 0 || error > Math.abs(value) * 10 ** -(digits + 1)) return null;
  return fromFraction(exactly(value)).latex;
}
/** The fraction that an ordinary decimal number stands for. */
function exactly(value) {
  const [size, exponent] = value.toExponential(16).split('e');
  const n = BigInt(size.replace('.', ''));
  const shift = Number(exponent) - 16;
  return shift < 0 ? q.rational(n, 10n ** BigInt(-shift)) : q.rational(n * 10n ** BigInt(shift));
}

/** A definite integral with no exact answer, as eight digits. Null unless two ways of adding it up agree. */
function roughly(node) {
  if (node.type !== 'integral' || !node.from || lettersIn([node.from, node.to]).size || othersIn(node).length) return null;
  const limits = [node.from, node.to].map((limit) => (limit.type === 'infinity' ? (limit.negative ? -Infinity : Infinity) : workOut(limit).value));
  const height = (at) => workOut(node.inside, { [node.variable]: at });
  const [first, second] = [40, 97].map((pieces) => areaUnder((at) => height(at).value, ...limits, pieces));
  const lost = areaUnder((at) => height(at).error, ...limits, 40);
  if (!first?.size || !second || !lost) return null;
  const slack = Math.abs(first.area) * 1e-9;
  if (Math.abs(first.area - second.area) > slack || Math.abs(lost.area) > slack || Math.abs(first.area) < first.size / 100) return null;
  return fromFraction(exactly(Number(first.area.toPrecision(8)))).latex;
}

/**
 * The answer to a line: { latex, decimal, value, assuming }. `value` is there instead of
 * `latex` when the rest of the calculator can write the answer, such as 2sqrt(3)-2.
 */
export function workOutLine(tree) {
  const resolver = new Resolver();
  let bare = tree;
  while (bare.type === 'group') bare = bare.inside;
  let answer;
  try {
    answer = resolver.resolve(bare);
  } catch (error) {
    const close = error instanceof Problem && error.code === 'unsupported' ? roughly(bare) : null;
    if (close) return { latex: null, approximate: close, decimal: null, assuming: [] };
    throw error;
  }
  if (!isCalculus(bare)) answer = combine(answer, resolver.conditions);
  const assuming = [...resolver.conditions.found];
  if (!lettersIn(answer).size && !resolver.addsConstant) {
    const value = plainValue(answer);
    if (value) return { value, assuming };
  }
  if (resolver.addsConstant) answer = withoutNumbers(answer);
  let latex = write(answer);
  try {
    read(latex, { calculus: true });
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    latex = write(answer, true);
  }
  if (resolver.addsConstant) latex = `${latex === '0' ? '' : `${latex}+`}${lettersIn(tree).has('C') ? 'C_{1}' : 'C'}`;
  return { latex, decimal: resolver.addsConstant ? null : decimalOf(answer), assuming };
}

/** The exact value of an answer, or null if the rest of the calculator can't hold it, as with sin(2) or e^pi. */
function plainValue(tree) {
  try {
    return evaluate(tree);
  } catch (error) {
    if (error instanceof Problem) return null;
    throw error;
  }
}

/** Leaves out plain numbers that are added on, because the + C takes them in. */
function withoutNumbers(tree) {
  if (!lettersIn(tree).size) return t.zero;
  if (tree.type !== 'add' && tree.type !== 'subtract') return tree;
  const [left, right] = [withoutNumbers(tree.left), withoutNumbers(tree.right)];
  if (right === t.zero) return left;
  if (left === t.zero) return tree.type === 'add' ? right : t.negate(right);
  return { ...tree, left, right };
}

/** The letter to differentiate or integrate by, when the writer didn't say. */
export function pickVariable(tree) {
  const letters = [...lettersIn(tree)];
  const usual = ['x', 't'].find((name) => letters.includes(name)) ?? (letters.length === 1 ? letters[0] : null);
  if (!usual) throw new Problem('ambiguous', 'which letter to use', tree.at);
  return usual;
}
