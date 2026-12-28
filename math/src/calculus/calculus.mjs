// Works out lines with functions, derivatives and integrals in them.
//
// Compute Engine finds an answer, we write it, read it back, and check it with our own numbers.
import { Problem } from '../problem.mjs';
import { read, lettersIn } from '../read.mjs';
import { evaluate } from '../evaluate.mjs';
import { write as writeValue } from '../write.mjs';
import * as v from '../value.mjs';
import * as p from '../polynomial.mjs';
import * as q from '../rational.mjs';
import { fromFraction } from '../decimal.mjs';
import * as t from './tree.mjs';
import * as engine from './engine.mjs';
import * as check from './check.mjs';
import { differentiate } from './differentiate.mjs';
import * as clock from './clock.mjs';
import * as waves from './waves.mjs';
import { tidy, isPositive, isNeverNegative } from './tidy.mjs';
import { workOut } from './numbers.mjs';
import { write } from './write.mjs';

const isCalculus = (node) => node.type === 'derivative' || node.type === 'integral';
/** Whether there is a derivative or integral in a tree. */
export const hasCalculus = (tree) => [...t.nodes(tree)].some(isCalculus);
/** Whether a tree has those or a function, so that it is worked out here. */
export const needsCalculus = (tree) => {
  for (const node of t.nodes(tree)) if (node.type === 'function' || isCalculus(node)) return true;
  return false;
};

const signs = { '!=': '\\ne', '>': '>', '>=': '\\ge', '<': '<', '<=': '\\le' };
/** Something with the same sign, without a number that every term has: a+b for 2a+2b. */
function shortest(tree) {
  const value = plainValue(tree);
  if (!value || p.asRational(value.bottom)?.n !== 1n) return tree;
  const [first, ...rest] = p.terms(value.top).map(({ c }) => ({ n: c.n < 0n ? -c.n : c.n, d: c.d }));
  const shared = first && rest.every(({ n, d }) => n === first.n && d === first.d) ? v.divide(value, v.fromRational(first), () => {}) : value;
  return read(writeValue(shared))[0].sides[0];
}
/** Shortest first, then x, then a before b, and numbers last. */
const byLook = (a, b) => a.length - b.length || /^x/.test(b) - /^x/.test(a) || /^\d/.test(a) - /^\d/.test(b) || (a < b ? -1 : 1);
/** What the answers so far take for granted, as LaTeX. */
class Conditions {
  found = new Map();
  // What can't be 0 because the same thing with a minus is above 0.
  notZero = new Set();
  // Every need as it came in, for when the letter in it turns out to be the one of an integral.
  needs = [];
  add(left, sign) {
    this.needs.push({ left, sign });
    if (isPositive(left) || (sign === '>=' && isNeverNegative(left))) return;
    left = shortest(left);
    let latex = write(left);
    const flipped = write(shortest(t.negate(left)));
    // a+3 isn't 0 reads better than -a-3 isn't 0, and a<0 better than -a>0.
    const isOne = !/[+-]/.test(latex.slice(1));
    if (sign === '!=') latex = [latex, flipped].sort(byLook)[0];
    else if (isOne && latex.startsWith('-')) {
      latex = flipped;
      sign = sign === '>' ? '<' : '<=';
    }
    const all = this.found.get(latex) ?? new Set();
    this.found.set(latex, all.add(signs[sign]));
    if (sign === '>') this.notZero.add(flipped);
  }
  /** Drops what was found about the letter of a definite integral, which is gone once that is worked out. */
  leave(node, before) {
    const found = this.needs.slice(before);
    const about = found.filter(({ left }) => t.has(left, node.variable));
    if (!about.length) return;
    // A single missing point makes no difference to an area.
    if (!about.every((need) => need.sign === '!=' || check.holdsBetween(need, node))) throw new Problem('unsupported', 'part of the area is missing', node.at);
    const kept = this.needs.filter((need) => !about.includes(need));
    this.forget();
    kept.forEach(({ left, sign }) => this.add(left, sign));
  }
  forget() {
    this.found.clear();
    this.notZero.clear();
    this.needs = [];
  }
  get list() {
    return [...this.found].flatMap(([latex, all]) => {
      if (all.has('>') || (all.has('\\ge') && all.has('\\ne'))) return `${latex}>0`;
      if (all.has('<') || (all.has('\\le') && all.has('\\ne'))) return `${latex}<0`;
      if (this.notZero.has(latex) && all.has('\\ne')) return [];
      return [...all].map((sign) => `${latex}${sign}0`);
    });
  }
  /** Everything the question needs that its answer doesn't show, and what the answer needs from other letters. */
  collect(question, answer, { samples, wanted = [] }, x = null, gaps = true) {
    for (const { left, sign } of check.hiddenNeeds(question, answer, samples, ({ left }) => gaps || !t.has(left, x))) this.add(left, sign);
    for (const { left, sign } of [...wanted, ...letterNeeds(answer, question, x).filter((need) => need.sign === '!=')]) this.add(left, sign);
  }
}

/** What an answer needs from the letters other than x, unless the question shows it too. */
function letterNeeds(answer, question, x) {
  const known = new Set(check.needs(question).map(({ left, sign }) => sign + t.spelled(left)));
  return check.needs(answer).filter(({ left, sign }) => lettersIn(left).size && (!x || !t.has(left, x)) && !known.has(sign + t.spelled(left)));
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

// Letters that could change along with x, so that d/dx of y isn't simply 0. v_0 is a fixed start, but v_1 may not be.
const mayFollow = (name, x) => name !== x && !/_\{?0/.test(name) && (x === 't' ? /^(?:[fhp-su-zINPQSV]|\\theta)$/ : /^[fghu-z]$/).test(name.replace(/_.*/, ''));
/** Letters that nearly always stand for a fixed number. */
const isFixed = (name) => /^(?:[a-ckmnABCK]|\\pi)$/.test(name.replace(/_.*/, '')) || /_\{?0/.test(name);

/** Whether something without letters is exactly 0, such as cos(pi/2). */
const isZero = (tree) => [tree, ...answersFrom(() => engine.simplified(tree))].some((one) => {
  const value = plainValue(one);
  return value !== null && v.isZero(value);
});

/** Refuses something without a value, because its derivative and integral have none either. */
function mustExist(inside, variable, at) {
  const problem = check.whyNever(inside, isZero);
  if (problem) throw new Problem(problem, 'no value', at);
  if (!check.existsSomewhere(inside, variable)) throw new Problem('unsupported', 'no value anywhere we looked', at);
}

function derivative(node, conditions) {
  const { variable, order } = node;
  const letters = [...lettersIn(node.inside)];
  if (letters.some((name) => mayFollow(name, variable)) || (!letters.includes(variable) && !letters.every(isFixed))) {
    throw new Problem('ambiguous', `another letter could depend on ${variable}`, node.at);
  }
  mustExist(node.inside, variable, node.at);
  // One at a time, so that each is checked against the one before it.
  let inside = node.inside;
  for (let i = 0; i < order; i++) {
    const expected = differentiate(inside, variable);
    const answers = [
      ...answersFrom(() => engine.derivative({ inside, variable, order: 1 })),
      // Going straight there from the start often gives something shorter, but gets slow.
      ...(i > 0 && i < 3 ? answersFrom(() => engine.derivative({ inside: node.inside, variable, order: i + 1 })) : []),
    ];
    if (!answers.length) answers.push(...answersFrom(() => engine.simplified(expected)), expected);
    const checked = settle(answers, (tree) => check.checkEqual(expected, tree, variable));
    conditions.collect(inside, checked.tree, checked, variable);
    inside = checked.tree;
  }
  return inside;
}

/** The derivative of an integral without limits, which is what was inside it. Null if that isn't what is asked. */
function derivativeOfIntegral({ inside: bracketed, variable, order }, conditions) {
  const { type, inside, from, variable: by } = bare(bracketed);
  if (type !== 'integral' || from || by !== variable || [...t.nodes(inside)].some(isCalculus)) return null;
  mustExist(inside, variable, inside.at);
  const checked = settle([inside, ...answersFrom(() => engine.simplified(inside))], (tree) => check.checkEqual(inside, tree, variable));
  conditions.collect(inside, checked.tree, checked, variable);
  return order === 1 ? checked.tree : derivative({ inside: checked.tree, variable, order: order - 1 }, conditions);
}

/**
 * What must hold for the area under f between two limits to have no break in it, or null if we can't say.
 * From 1 to x, 1/t needs x>0.
 */
function clearOfBreaks({ inside, variable, from, to }) {
  const risky = check.needs(inside).filter(({ left }) => t.has(left, variable) && !isPositive(left));
  if (!risky.length) return [];
  if (!risky.every(({ left }) => left.type === 'letter')) return null;
  const [fixed, moving] = lettersIn(from).size ? [to, from] : [from, to];
  const start = lettersIn(fixed).size ? NaN : workOut(fixed).value;
  if (start > 0) return [{ left: moving, sign: '>' }];
  if (start < 0 && risky.every(({ sign }) => sign === '!=')) return [{ left: t.negate(moving), sign: '>' }];
  return start === 0 && risky.every(({ sign }) => sign === '>=') ? [{ left: moving, sign: '>' }] : null;
}
const bare = (tree) => (tree.type === 'group' ? bare(tree.inside) : tree);

/**
 * The derivative of the area from a(x) to b(x) under f, which is f(b)b'-f(a)a'. Null unless x is only in the
 * limits and we know when the area exists.
 */
function derivativeOfArea({ inside: bracketed, variable, order }, conditions) {
  const node = bare(bracketed);
  if (node.type !== 'integral' || !node.from || node.variable === variable || t.has(node.inside, variable)) return null;
  const { inside, from, to } = node;
  const letters = lettersIn([inside, from, to]);
  if ([...letters].some((name) => name !== node.variable && mayFollow(name, variable))) return null;
  if ([...t.nodes(inside), ...t.nodes(from), ...t.nodes(to)].some((part) => isCalculus(part) || part.type === 'infinity')) return null;
  const wanted = clearOfBreaks(node);
  if (!wanted || !check.existsSomewhere(inside, node.variable)) return null;
  const edge = (limit) => t.multiply(replaced(inside, node.variable, limit), differentiate(limit, variable));
  const expected = t.subtract(edge(to), edge(from));
  mustExist(t.add(from, to), variable, node.at);
  const checked = settle([...answersFrom(() => engine.simplified(expected)), expected], (tree) => check.checkEqual(expected, tree, variable, wanted));

  conditions.collect(t.add(from, to), checked.tree, checked, variable);
  letterNeeds(inside, checked.tree, node.variable).forEach(({ left, sign }) => conditions.add(left, sign));
  wanted.forEach(({ left, sign }) => conditions.add(left, sign));
  return order === 1 ? checked.tree : derivative({ inside: checked.tree, variable, order: order - 1 }, conditions);
}

/** A tree with something else in place of a letter. */
const replaced = (tree, name, other) => t.rewrite(tree, (node) => (node.type === 'letter' && node.name === name ? other : node));

/** The answers that `ask` comes up with, or none if it can't. */
function answersFrom(ask) {
  try {
    return ask().answers ?? [];
  } catch (error) {
    if (error instanceof Problem) return [];
    throw error;
  }
}

/** Whether our own method should go first: sin(x)cos(2x), or either with e^x or other letters. */
const isWave = (tree) => {
  const all = [...t.nodes(tree)];
  const inside = new Set(all.filter(({ name }) => name === 'sin' || name === 'cos').map((node) => t.spelled(node.inside)));
  return inside.size > 1 || (inside.size === 1 && (lettersIn(tree).size > 1 || all.some(({ type, base }) => type === 'power' && base.name === 'e')));
};
/** The integral of a number times x to a power, such as x/sqrt(x), or none. Compute Engine doesn't know x^{-1/3}. */
function powerRule({ inside, variable }) {
  let c = t.one;
  let power = null;
  try {
    const visit = (tree, sign) => {
      if (tree.type === 'group') visit(tree.inside, sign);
      else if (!t.has(tree, variable)) c = sign > 0 ? t.multiply(c, tree) : t.divide(c, tree);
      else if (tree.type === 'multiply' || tree.type === 'divide') {
        visit(tree.left, sign);
        visit(tree.right, tree.type === 'divide' ? -sign : sign);
      } else {
        if (!['letter', 'power', 'root'].includes(tree.type)) throw new Problem('unsupported', 'not a power');
        const exponent = tree.type === 'letter' ? t.one : tree.type === 'power' ? tree.exponent : t.divide(t.one, tree.index ?? t.number(2n));
        const base = tree.type === 'letter' ? tree : bare(tree.base ?? tree.inside);
        const inner = base.type === 'power' ? t.multiply(exponent, base.exponent) : exponent;
        const root = base.type === 'power' ? bare(base.base) : base;
        if (root.type !== 'letter' || lettersIn(inner).size) throw new Problem('unsupported', 'not a power');
        power = sign > 0 ? (power ? t.add(power, inner) : inner) : t.subtract(power ?? t.zero, inner);
      }
    };
    visit(inside, 1);
    const next = plainValue(t.add(power, t.one));
    if (!next || v.isZero(next)) return [];
    const exponent = read(writeValue(next))[0].sides[0];
    return [t.divide(t.multiply(c, t.power(t.letter(variable), exponent)), exponent)];
  } catch (error) {
    if (error instanceof Problem) return [];
    throw error;
  }
}

/** The straight line ax+b as trees { a, b }, or null if a tree isn't one with plain numbers in it. */
function asLine(tree, x) {
  if (!t.has(tree, x) || lettersIn(tree).size > 1) return null;
  const [slope, start] = [plainValue(differentiate(tree, x)), plainValue(replaced(tree, x, t.zero))];
  if (!slope || !start || v.isZero(slope) || [slope, start].some((value) => !v.asRational(value))) return null;
  return { a: read(writeValue(slope))[0].sides[0], b: read(writeValue(start))[0].sides[0] };
}
/** Something in x with x=(u-b)/a put in, where u is the line ax+b. It is still called x. */
const inTermsOf = (line, { a, b }, tree, x) => {
  const u = t.letter(x);
  const swap = (node) => {
    if (node.type !== 'letter' && t.spelled(node) === t.spelled(line)) return u;
    return node.type === 'letter' && node.name === x ? t.divide(t.subtract(u, b), a) : t.mapParts(node, swap);
  };
  return swap(tree);
};

/** Integrates x/sqrt(x+1) and the like by writing u for what is under the root. */
function bySubstitution({ inside, variable }) {
  for (const node of t.nodes(inside)) {
    const line = node.type === 'root' ? bare(node.inside) : node.type === 'power' ? bare(node.base) : null;
    const parts = line && line.type !== 'letter' && asLine(line, variable);
    if (!parts) continue;
    const easier = { inside: t.divide(inTermsOf(line, parts, inside, variable), parts.a), variable };
    const found = answersFrom(() => engine.integral({ ...easier, from: null, to: null }));
    return (found.length ? found : powerRule(easier)).map((tree) => replaced(tree, variable, line));
  }
  return [];
}

/**
 * The same area, moved so that its break is at 0, where decimals are finest. Beside 1, they are too coarse
 * for 1/(x-1)^{2/3}. The same integral comes back if it has no single break to move.
 */
function centered(node) {
  const { inside, variable, from, to } = node;
  const risky = check.needs(inside).map(({ left }) => left).filter((left) => t.has(left, variable) && !isPositive(left));
  const [line] = risky;
  const parts = line && line.type !== 'letter' && risky.every((left) => t.spelled(left) === t.spelled(line)) && asLine(line, variable);
  if (!parts) return node;
  const moved = (limit) => {
    const at = t.add(t.multiply(parts.a, limit), parts.b);
    return limit.type === 'infinity' ? { ...limit, negative: limit.negative !== workOut(parts.a).value < 0 } : canceled(at) ?? at;
  };
  return { ...node, inside: t.divide(inTermsOf(line, parts, inside, variable), parts.a), from: moved(from), to: moved(to) };
}

/** Antiderivatives, from our own method and from Compute Engine. */
function antiderivatives(node) {
  const bySelf = () => answersFrom(() => ({ answers: [waves.integral(node)] }));
  // Compute Engine can take seconds to give up on e^{2x}sin(3x), so it isn't asked if we have an answer.
  const quick = isWave(node.inside) ? bySelf() : [];
  if (quick.length) return quick;
  const found = answersFrom(() => engine.integral({ ...node, from: null, to: null }));
  if (found.length) return found;
  const own = bySelf();
  if (own.length) return own;
  const simple = powerRule(node);
  return simple.length ? simple : bySubstitution(node);
}

function indefinite({ inside, variable }, conditions) {
  const answers = antiderivatives({ inside, variable });
  if (!answers.length) throw new Problem('unsupported', 'no integral found');
  const others = [...lettersIn(inside)].filter((name) => name !== variable);
  const checked = settle(answers, (tree) => {
    const needed = letterNeeds(tree, inside, variable);
    const slope = differentiate(tree, variable);
    // arcsin(x/a) is only right for a>0, which nothing in it shows.
    const tries = [[], ...others.map((name) => [{ left: t.letter(name), sign: '>' }])];
    let refused;
    for (const extra of tries) {
      const wanted = [...needed, ...extra];
      try {
        const { samples } = check.checkEqual(inside, slope, variable, wanted);
        // The slope of ln(x) and of ln|x| are written the same, but only one exists below 0.
        check.checkCovers(inside, tree, samples, wanted);
        return { samples, wanted };
      } catch (error) {
        if (!(error instanceof Problem) || error.code !== 'unsupported') throw error;
        refused ??= error;
      }
    }
    throw refused;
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
    const difference = t.subtract(replaced(tree, variable, to), replaced(tree, variable, from));
    const simple = answersFrom(() => engine.simplified(difference));
    return simple.length ? simple : [difference];
  });
}

/** An area out to infinity under a fading wave: { answers, wanted }, or null. */
function fading(node) {
  try {
    const { answer, wanted } = waves.toInfinity(node);
    return { answers: [...answersFrom(() => engine.simplified(answer)), answer], wanted };
  } catch (error) {
    if (error instanceof Problem) return null;
    throw error;
  }
}

function definite(node, conditions) {
  const { inside, variable, from, to } = node;
  if (t.has(from, variable) || t.has(to, variable)) throw new Problem('ambiguous', `${variable} is in the limits and inside`, node.at);
  mustExist(inside, variable, node.at);
  const others = othersIn(node);
  // Before anything else, look for a place in between where the area has no end.
  const easier = centered(node);
  const isEndless = !others.length && check.area(easier)?.endless;
  if (isEndless) throw new Problem('undefined', 'this area has no end', node.at);
  const isFinite = from.type !== 'infinity' && to.type !== 'infinity';
  const faded = isFinite ? null : fading(node);
  if (!faded && others.length && check.dependsOnLetters(node)) {
    throw new Problem('unsupported', 'whether this area has an end depends on the letters', node.at);
  }
  let answers = faded?.answers ?? (isFinite && isWave(inside) ? betweenLimits(node) : []);
  if (!answers.length) {
    const found = askForIntegral(node);
    // Only say that there is no value if our own numbers don't settle either.
    if (found.endless && !others.length && !check.area(easier)) throw new Problem('undefined', 'this area has no end', node.at);
    answers = found.answers ?? (isFinite ? betweenLimits(node) : []);
  }
  if (!answers.length) throw new Problem('unsupported', 'no integral found', node.at);
  const question = t.add(from.type === 'infinity' ? t.zero : from, to.type === 'infinity' ? t.zero : to);
  const given = [...check.needs(inside), ...check.needs(question)].filter(({ left }) => lettersIn(left).size && !t.has(left, variable));
  const checked = settle(answers, (tree) => {
    const wanted = [...given, ...(faded?.wanted ?? []), ...letterNeeds(tree, t.zero, null)];
    const { samples } = check.checkArea(easier, tree, wanted, Boolean(faded));
    const notZero = check.wrongAtZero(easier, tree, wanted, Boolean(faded)).map((name) => ({ left: t.letter(name), sign: '!=' }));
    return { samples, wanted: [...wanted, ...notZero] };
  });
  checked.wanted.forEach(({ left, sign }) => conditions.add(left, sign));
  return checked.tree;
}

/** Replaces every derivative and integral in a tree with its answer, from the inside out. */
class Resolver {
  conditions = new Conditions();
  addsConstant = false;
  // The letters of the derivatives we are inside of.
  around = [];

  /** `free` is whether a + C here would still be a + C at the end. */
  resolve(node, free = true) {
    if (node.type === 'matrix' || node.type === 'determinant' || node.type === 'transpose') throw new Problem('unsupported', 'calculus with matrices', node.at);
    try {
      if (node.type === 'derivative') {
        const short = derivativeOfIntegral(node, this.conditions) ?? derivativeOfArea(node, this.conditions);
        if (short) return short;
        const before = this.addsConstant;
        this.around.push(node.variable);
        const inside = this.resolve(node.inside);
        this.around.pop();
        this.addsConstant = before; // the derivative of C is 0
        return derivative({ ...node, inside }, this.conditions);
      }
      if (node.type === 'integral') {
        const { variable } = node;
        const before = this.conditions.needs.length;
        const solved = t.mapParts(node, (part) => this.resolve(part, false));
        const letters = [...lettersIn(solved.inside)];
        if (letters.length && !letters.includes(variable) && !letters.every(isFixed)) {
          throw new Problem('ambiguous', `another letter could depend on ${variable}`, node.at);
        }
        if (node.from) {
          this.conditions.leave(solved, before);
          return definite(solved, this.conditions);
        }
        mustExist(solved.inside, variable, node.at);
        if (!free) throw new Problem('unsupported', 'the + C would change along with something else');
        this.addsConstant = true;
        return indefinite(solved, this.conditions);
      }
    } catch (error) {
      if (error instanceof Problem) error.at ??= node.at;
      throw error;
    }
    const still = { group: () => true, negate: () => true, add: () => true, subtract: () => true };
    // k(x^2/2+C) is kx^2/2 plus another constant.
    // But a(a^2/2+C) isn't a^3/2+C.
    still.multiply = (part) => {
      const changing = new Set([...this.around, ...[...t.nodes(part)].filter(isCalculus).map(({ variable }) => variable)]);
      return [...lettersIn(part === node.left ? node.right : node.left)].every((name) => isFixed(name) && !changing.has(name));
    };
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
    const problem = check.whyNothing(tree, isZero);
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
  return fromFraction(exactly(value, 17)).latex;
}
/** The fraction that an ordinary decimal number stands for, rounded to some digits. */
function exactly(value, kept) {
  const [size, exponent] = value.toExponential(kept - 1).split('e');
  const n = BigInt(size.replace('.', ''));
  const shift = Number(exponent) - (kept - 1);
  return shift < 0 ? q.rational(n, 10n ** BigInt(-shift)) : q.rational(n * 10n ** BigInt(shift));
}

/** A definite integral with no exact answer, as eight digits. Null unless two ways of adding it up agree. */
function roughly(node) {
  if (node.type !== 'integral' || !node.from || othersIn(node).length) return null;
  if ([...t.nodes(node.inside)].some(isCalculus)) return null;
  const [first, second] = [40, 97].map((pieces) => check.area(node, {}, { pieces }));
  if (!first?.size || !second?.size || first.precision > 1e-9 || second.precision > 1e-9) return null;
  const lost = check.area(node, {}, { pieces: 40, height: (at) => workOut(node.inside, { [node.variable]: at }).error });
  if (!lost) return null;
  const slack = Math.abs(first.area) * 1e-9;
  if (Math.abs(first.area - second.area) > slack || Math.abs(lost.area) > slack || Math.abs(first.area) < first.size / 100) return null;
  return fromFraction(exactly(first.area, 8)).latex;
}

/**
 * The answer to a line: { latex, decimal, value, assuming }. `value` is there instead of
 * `latex` when the rest of the calculator can write the answer, such as 2sqrt(3)-2.
 */
export function workOutLine(tree) {
  clock.start();
  const resolver = new Resolver();
  const line = bare(tree);
  let answer;
  try {
    answer = resolver.resolve(line);
  } catch (error) {
    const close = error instanceof Problem && error.code === 'unsupported' ? roughly(line) : null;
    if (close) return { latex: null, approximate: close, decimal: null, assuming: [] };
    throw error;
  }
  if (!isCalculus(line)) answer = combine(answer, resolver.conditions);
  const assuming = resolver.conditions.list;
  if (!lettersIn(answer).size && !resolver.addsConstant) {
    const value = plainValue(answer);
    if (value) return { value, assuming };
  }
  if (resolver.addsConstant) answer = withoutConstants(answer);
  let latex = write(answer);
  try {
    read(latex, { calculus: true });
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    latex = write(answer, true);
  }
  if (resolver.addsConstant) latex = `${latex === '0' ? '' : `${latex}+`}${freeConstant(answer)}`;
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

const isConstantName = (name) => /^C(?:_|$)/.test(name);
/** Leaves out plain numbers and any C that are added on, because the + C takes them in. */
function withoutConstants(tree) {
  if ([...lettersIn(tree)].every(isConstantName)) return t.zero;
  if (tree.type === 'group') return withoutConstants(tree.inside);
  if (tree.type !== 'add' && tree.type !== 'subtract') return tree;
  const [left, right] = [withoutConstants(tree.left), withoutConstants(tree.right)];
  if (right === t.zero) return left;
  if (left === t.zero) return tree.type === 'add' ? right : t.negate(right);
  return { ...tree, left, right };
}
/** C, or C_1 and so on if the answer already has a C. */
function freeConstant(answer) {
  const taken = new Set([...lettersIn(answer)].map((name) => name.replace(/[{}]/g, '')));
  if (!taken.has('C')) return 'C';
  let i = 1;
  while (taken.has(`C_${i}`)) i++;
  return `C_{${i}}`;
}

/** The letter to differentiate or integrate by, when the writer didn't say. */
export function pickVariable(tree) {
  const letters = [...lettersIn(tree)];
  const usual = ['x', 't'].find((name) => letters.includes(name)) ?? (letters.length === 1 ? letters[0] : null);
  if (!usual) throw new Problem('ambiguous', 'which letter to use', tree.at);
  return usual;
}
