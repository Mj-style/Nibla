// Integrates sums of x^n times e^{ax+b} times sin(cx+d) or cos(cx+d), such as e^{2x}sin(3x).
//
// Compute Engine gives up on many of these, and they turn up all the time in differential equations.
// A term is { c, n, u, name, v }: the number c times x^n times e^u times sin or cos of v. u and v
// are { slope, start }, for slope times x plus start, and name is null if there is no sin or cos.
import * as p from '../polynomial.mjs';
import * as v from '../value.mjs';
import * as q from '../rational.mjs';
import { Problem } from '../problem.mjs';
import { read, lettersIn } from '../read.mjs';
import { evaluate } from '../evaluate.mjs';
import { write } from '../write.mjs';
import * as t from './tree.mjs';
import { workOut } from './numbers.mjs';

const mostTerms = 200;
const nothing = v.fromNumber(0);
const flat = { slope: nothing, start: nothing };
const half = v.fromRational(q.rational(1n, 2n));
const over = (a, b) => v.divide(a, b, () => {});
const refuse = (why) => {
  throw new Problem('unsupported', why);
};

/** A tree without functions as [power of x, value] pairs. */
function powersOf(tree, x) {
  const { top, bottom } = evaluate(tree);
  if (p.atoms(bottom).has(x)) refuse('x under a division');
  const found = new Map();
  for (const { c, m } of p.terms(top)) {
    const { n, d } = p.powerOf(m, x);
    if (d !== 1n || n < 0n) refuse('not a whole power');
    const rest = v.fromPolynomial(p.term(c, m.filter(([atom]) => atom !== x)));
    found.set(Number(n), v.add(found.get(Number(n)) ?? nothing, rest));
  }
  return [...found].map(([n, value]) => [n, over(value, v.fromPolynomial(bottom))]);
}

function line(tree, x) {
  const powers = new Map(powersOf(tree, x));
  if ([...powers.keys()].some((n) => n > 1)) refuse('not a straight line');
  return { slope: powers.get(1) ?? nothing, start: powers.get(0) ?? nothing };
}
const combine = (a, b, work) => ({ slope: work(a.slope, b.slope), start: work(a.start, b.start) });

/** sin a cos b and so on, as half a sum of two single ones. */
function times(a, b) {
  const both = { n: a.n + b.n, u: combine(a.u, b.u, v.add) };
  const c = v.multiply(a.c, b.c);
  if (!a.name || !b.name) return [{ ...both, c, name: a.name ?? b.name, v: a.name ? a.v : b.v }];
  if (a.name === 'cos' && b.name === 'sin') return times(b, a);
  const [sum, gap] = [combine(a.v, b.v, v.add), combine(a.v, b.v, v.subtract)];
  const halved = v.multiply(c, half);
  if (a.name === 'sin' && b.name === 'cos') return [{ ...both, c: halved, name: 'sin', v: sum }, { ...both, c: halved, name: 'sin', v: gap }];
  const sign = a.name === 'sin' ? v.negate(halved) : halved;
  return [{ ...both, c: halved, name: 'cos', v: gap }, { ...both, c: sign, name: 'cos', v: sum }];
}
const product = (left, right) => tidied(left.flatMap((a) => right.flatMap((b) => times(a, b))));

const key = ({ n, u, name, v: wave }) => [n, name, ...[u.slope, u.start, wave.slope, wave.start].map(write)].join(' ');
/** Adds up terms that differ only in the number in front. */
function tidied(terms) {
  const found = new Map();
  for (let term of terms) {
    const isStill = v.isZero(term.v.slope) && v.isZero(term.v.start);
    if (term.name && isStill) term = term.name === 'sin' ? { ...term, c: nothing } : { ...term, name: null };
    const same = found.get(key(term));
    found.set(key(term), same ? { ...term, c: v.add(same.c, term.c) } : term);
  }
  const left = [...found.values()].filter(({ c }) => !v.isZero(c));
  if (left.length > mostTerms) throw new Problem('too-big', 'too many terms');
  return left;
}

function termsOf(tree, x) {
  const terms = (part) => termsOf(part, x);
  const scaled = (part, c) => terms(part).map((term) => ({ ...term, c: v.multiply(term.c, c) }));
  const minus = v.fromNumber(-1);
  const isWave = [...t.nodes(tree)].some((node) => node.type === 'function' || (node.type === 'power' && node.base.name === 'e' && t.has(node.exponent, x)));
  if (!isWave) return powersOf(tree, x).map(([n, c]) => ({ c, n, u: flat, name: null, v: flat }));
  if (tree.type === 'group') return terms(tree.inside);
  if (tree.type === 'negate') return scaled(tree.inside, minus);
  if (tree.type === 'add') return tidied([...terms(tree.left), ...terms(tree.right)]);
  if (tree.type === 'subtract') return tidied([...terms(tree.left), ...scaled(tree.right, minus)]);
  if (tree.type === 'multiply') return product(terms(tree.left), terms(tree.right));
  if (tree.type === 'divide') return scaled(tree.left, over(v.fromNumber(1), evaluate(tree.right)));
  if (tree.type === 'function' && (tree.name === 'sin' || tree.name === 'cos')) return [{ c: v.fromNumber(1), n: 0, u: flat, name: tree.name, v: line(tree.inside, x) }];
  if (tree.type === 'power' && tree.base.name === 'e') return [{ c: v.fromNumber(1), n: 0, u: line(tree.exponent, x), name: null, v: flat }];
  const exponent = tree.type === 'power' ? t.asFraction(tree.exponent) : null;
  if (exponent?.d !== 1n || exponent.n < 1n || exponent.n > 8n) refuse('not made of waves');
  const base = terms(tree.base);
  let result = base;
  for (let i = 1n; i < exponent.n; i++) result = product(result, base);
  return result;
}

/** Integrates one term by parts: x^n f becomes x^n F minus the integral of n x^{n-1} F. */
function integrate(term) {
  const { c, n, u, name, v: wave } = term;
  const [a, w] = [u.slope, name ? wave.slope : nothing];
  if (v.isZero(a) && v.isZero(w)) return [{ ...term, n: n + 1, c: over(c, v.fromNumber(n + 1)) }];
  const size = v.add(v.multiply(a, a), v.multiply(w, w));
  const part = (factor, which) => ({ ...term, name: which, c: over(v.multiply(c, factor), size) });
  // With no sin or cos, w is 0 and this is just e^u / a.
  const whole = [part(a, name), ...(name ? [part(name === 'sin' ? v.negate(w) : w, name === 'sin' ? 'cos' : 'sin')] : [])].filter((one) => !v.isZero(one.c));
  if (n === 0) return whole;
  return [...whole, ...whole.flatMap((one) => integrate({ ...one, n: n - 1, c: v.multiply(one.c, v.fromNumber(-n)) }))];
}

const asTree = (value) => read(write(value))[0].sides[0];

/** Terms that all belong together, as a tree. */
function written(terms, variable) {
  const x = t.letter(variable);
  const straight = ({ slope, start }) => {
    const moving = t.multiply(asTree(slope), x);
    return v.isZero(slope) ? asTree(start) : v.isZero(start) ? moving : t.add(moving, asTree(start));
  };
  if (!terms.length) return t.zero;
  return terms
    .map(({ c, n, u, name, v: wave }) => {
      // sin(-x) is -sin(x), and cos(-x) is cos(x).
      if (name && write(wave.slope).startsWith('-')) {
        wave = { slope: v.negate(wave.slope), start: v.negate(wave.start) };
        if (name === 'sin') c = v.negate(c);
      }
      const factors = [asTree(c)];
      if (n) factors.push(t.power(x, t.number(BigInt(n))));
      if (!v.isZero(u.slope) || !v.isZero(u.start)) factors.push(t.power(t.e, straight(u)));
      if (name) factors.push(t.call(name, straight(wave)));
      return factors.reduce(t.multiply);
    })
    .reduce(t.add);
}

const antiderivative = ({ inside, variable }) => tidied(termsOf(inside, variable).flatMap(integrate));

/** An antiderivative as a tree, or a refusal if the function isn't made of these. */
export const integral = (node) => written(antiderivative(node), node.variable);

/**
 * The area out to infinity, on one side, when every term fades away: { answer, wanted }, where `wanted`
 * says what must be above 0 for that. It is how Laplace transforms such as e^{-st}sin(3t) come out.
 */
export function toInfinity({ inside, variable, from, to }) {
  const isRight = to.type === 'infinity' && !to.negative;
  const edge = isRight ? from : to;
  if (edge.type === 'infinity' || (!isRight && !(from.type === 'infinity' && from.negative))) refuse('no single edge');
  const terms = antiderivative({ inside, variable });
  const wanted = tidied(termsOf(inside, variable)).map(({ u }) => ({ left: asTree(isRight ? v.negate(u.slope) : u.slope), sign: '>' }));
  for (const { left } of wanted) if (!lettersIn(left).size && !(workOut(left).value > 0)) refuse('it does not fade');
  const height = t.rewrite(written(terms, variable), (node) => (node.type === 'letter' && node.name === variable ? edge : node));
  return { answer: isRight ? t.negate(height) : height, wanted: wanted.filter(({ left }) => lettersIn(left).size) };
}
