// Asks Compute Engine to do calculus.
//
// It never sees LaTeX, because it misreads some of it without a warning. It gets the tree our own
// reader made, and its answer comes back as a tree. Nothing here is trusted: check.mjs has the last word.
import { ComputeEngine, CancellationError } from '@cortex-js/compute-engine';
import { Problem } from '../problem.mjs';
import { lettersIn } from '../read.mjs';
import * as t from './tree.mjs';
import { tick, timeLeft } from './clock.mjs';

const longestWait = 2500; // milliseconds, for one question
let engine = null;

const names = {
  sin: 'Sin', cos: 'Cos', tan: 'Tan', sec: 'Sec', csc: 'Csc', cot: 'Cot',
  arcsin: 'Arcsin', arccos: 'Arccos', arctan: 'Arctan', sinh: 'Sinh', cosh: 'Cosh', tanh: 'Tanh', ln: 'Ln',
}; // prettier-ignore
const ours = Object.fromEntries(Object.entries(names).map(([name, theirs]) => [theirs, name]));

/** Letters get plain names, because some, such as N and D, mean something else to Compute Engine. */
const nicknames = (tree, more = []) => new Map([...new Set([...lettersIn(tree), ...more])].sort().map((name, i) => [name, `v${i}`]));

function toTheirs(tree, nicknamed) {
  const send = (part) => toTheirs(part, nicknamed);
  const exact = t.asFraction(tree);
  if (exact) return exact.d === 1n ? { num: String(exact.n) } : ['Rational', { num: String(exact.n) }, { num: String(exact.d) }];
  switch (tree.type) {
    case 'letter':
      return nicknamed.get(tree.name);
    case 'constant':
      return tree.name === 'e' ? 'ExponentialE' : 'Pi';
    case 'infinity':
      return tree.negative ? 'NegativeInfinity' : 'PositiveInfinity';
    case 'group':
      return send(tree.inside);
    case 'negate':
      return ['Negate', send(tree.inside)];
    case 'add':
    case 'subtract':
    case 'multiply':
    case 'divide':
      return [tree.type[0].toUpperCase() + tree.type.slice(1), send(tree.left), send(tree.right)];
    case 'power':
      // It can't integrate \sqrt{x}^3 unless it is x^{3/2}.
      if (tree.base.type === 'root' && !tree.base.index && t.asFraction(tree.exponent)) return ['Power', send(tree.base.inside), send(t.divide(tree.exponent, t.number(2n)))];
      return ['Power', send(tree.base), send(tree.exponent)];
    case 'root':
      return tree.index ? ['Root', send(tree.inside), send(tree.index)] : ['Sqrt', send(tree.inside)];
    case 'absolute':
      return ['Abs', send(tree.inside)];
    case 'factorial':
      return ['Factorial', send(tree.inside)];
    case 'function':
      return tree.name === 'log' ? ['Log', send(tree.inside), send(tree.base)] : [names[tree.name], send(tree.inside)];
  }
  throw new Problem('unsupported', `${tree.type} in calculus`, tree.at);
}

const unknown = (what) => {
  throw new Problem('unsupported', `no answer we can write: ${what}`);
};

function wholeNumber(json) {
  const text = String(json?.num ?? json);
  // A decimal means that Compute Engine had no exact answer.
  return /^[+-]?\d+$/.test(text) ? BigInt(text) : unknown(text);
}

/** Their answer as a tree. Anything we don't know how to write is refused. */
function toOurs(json, letters) {
  if (typeof json === 'number' || json?.num !== undefined) return t.number(wholeNumber(json));
  if (typeof json === 'string') {
    if (letters.has(json)) return t.letter(letters.get(json));
    const constants = { Pi: t.pi, ExponentialE: t.e, Half: t.fraction(1n, 2n) };
    return constants[json] ?? unknown(json);
  }
  if (!Array.isArray(json)) return unknown(JSON.stringify(json));
  const [head, ...rest] = json;
  if (head === 'Rational' && rest.length === 2) return t.fraction(wholeNumber(rest[0]), wholeNumber(rest[1]));
  // 1/a where a > 0. Our own check finds out which letters must be positive.
  if (head === 'If' && rest.length === 2) return toOurs(rest[1], letters);
  const parts = rest.map((part) => toOurs(part, letters));
  const [a, b] = parts;
  if (head === 'Add' && a) return parts.reduce((sum, part) => (part.type === 'negate' ? t.subtract(sum, part.inside) : t.add(sum, part)));
  if (head === 'Multiply' && a) return parts.reduce(t.multiply);
  if (parts.length === 2) {
    if (head === 'Subtract') return t.subtract(a, b);
    if (head === 'Divide') return t.divide(a, b);
    if (head === 'Power') return t.power(a, b);
    if (head === 'Root') return { ...t.root(a), index: b };
    if (head === 'Log') return { ...t.call('log', a), base: b };
  }
  if (parts.length === 1) {
    if (head in ours) return t.call(ours[head], a);
    if (head === 'Negate') return t.negate(a);
    if (head === 'Sqrt') return t.root(a);
    if (head === 'Square') return t.square(a);
    if (head === 'Exp') return t.power(t.e, a);
    if (head === 'Sech') return t.divide(t.one, t.call('cosh', a));
    if (head === 'Csch') return t.divide(t.one, t.call('sinh', a));
    if (head === 'Coth') return t.divide(t.call('cosh', a), t.call('sinh', a));
    if (head === 'Abs') return t.absolute(a);
    if (head === 'Sign') return t.divide(a, t.absolute(a));
    if (head === 'Log') return { ...t.call('log', a), base: t.number(10n) };
    if (head === 'Lb') return { ...t.call('log', a), base: t.number(2n) };
    // Functions that students rarely write, in terms of ln.
    if (head === 'Arsinh') return t.call('ln', t.add(a, t.root(t.add(t.square(a), t.one))));
    if (head === 'Arcosh') return t.call('ln', t.add(a, t.root(t.subtract(t.square(a), t.one))));
    if (head === 'Artanh') return t.divide(t.call('ln', t.divide(t.add(t.one, a), t.subtract(t.one, a))), t.number(2n));
  }
  return unknown(head);
}

/** Answers with trees that should all be right, or with { endless: true } if Compute Engine says there is no finite answer. */
function ask(question, nicknamed) {
  tick();
  let found;
  try {
    engine ??= new ComputeEngine();
    // What it learns about a letter in one question must not leak into the next.
    engine.pushScope();
    try {
      found = engine.withTimeLimit(Math.max(1, Math.min(longestWait, timeLeft())), () => {
        const answer = engine.expr(question).evaluate();
        return [answer.json, answer.simplify().json];
      });
    } finally {
      engine.popScope();
    }
  } catch (error) {
    if (error instanceof CancellationError) throw new Problem('too-big', 'took too long');
    if (error instanceof RangeError) throw error;
    throw new Problem('unsupported', `Compute Engine failed: ${error.message}`);
  }
  if (['NaN', 'PositiveInfinity', 'NegativeInfinity', 'ComplexInfinity'].includes(found[0])) return { endless: true };
  const letters = new Map([...nicknamed].map(([name, nickname]) => [nickname, name]));
  const answers = [];
  let refused;
  for (const json of found) {
    try {
      answers.push(toOurs(json, letters));
    } catch (error) {
      if (!(error instanceof Problem)) throw error;
      refused = error;
    }
  }
  if (!answers.length) throw refused;
  return { answers };
}

export function derivative({ inside, variable, order }) {
  const nicknamed = nicknames(inside, [variable]);
  return ask(['D', toTheirs(inside, nicknamed), ...Array(order).fill(nicknamed.get(variable))], nicknamed);
}

export function integral({ inside, variable, from, to }) {
  const nicknamed = nicknames([inside, from, to], [variable]);
  const limits = from ? [from, to].map((limit) => toTheirs(limit, nicknamed)) : ['Nothing', 'Nothing'];
  return ask(['Integrate', toTheirs(inside, nicknamed), ['Limits', nicknamed.get(variable), ...limits]], nicknamed);
}

export function simplified(tree) {
  const nicknamed = nicknames(tree);
  return ask(toTheirs(tree, nicknamed), nicknamed);
}
