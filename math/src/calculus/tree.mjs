// Builds and takes apart the trees that read.mjs makes, for answers we put together ourselves.
import { lettersIn } from '../read.mjs';

export const number = (n) => (n < 0n ? negate(number(-n)) : { type: 'number', text: String(n) });
export const fraction = (n, d) => (n < 0n ? negate(fraction(-n, d)) : d === 1n ? number(n) : divide(number(n), number(d)));
export const zero = number(0n);
export const one = number(1n);
export const letter = (name) => ({ type: 'letter', name });
export const pi = { type: 'constant', name: '\\pi' };
export const e = { type: 'constant', name: 'e' };
export const negate = (inside) => ({ type: 'negate', inside });
export const add = (left, right) => ({ type: 'add', left, right });
export const subtract = (left, right) => ({ type: 'subtract', left, right });
export const multiply = (left, right) => ({ type: 'multiply', left, right });
export const divide = (left, right) => ({ type: 'divide', left, right });
export const power = (base, exponent) => ({ type: 'power', base, exponent });
export const call = (name, inside) => ({ type: 'function', name, inside });
export const absolute = (inside) => ({ type: 'absolute', inside });
export const square = (inside) => power(inside, number(2n));
export const root = (inside) => ({ type: 'root', index: null, inside });

export const isNumber = (tree, value) => tree.type === 'number' && Number(tree.text) === value;
export const has = (tree, name) => lettersIn(tree).has(name);

const parts = ['left', 'right', 'base', 'exponent', 'inside', 'index', 'from', 'to'];
/** The same tree with `change` applied to each part directly inside it. */
export const mapParts = (tree, change) => {
  const mapped = { ...tree };
  for (const part of parts) if (tree[part]) mapped[part] = change(tree[part]);
  return mapped;
};
/** The same text for two trees that are written the same way, whatever brackets or places they have. */
export const spelled = (tree) => {
  if (tree.type === 'group') return spelled(tree.inside);
  return `${tree.type}:${tree.name ?? tree.text ?? ''}(${parts.map((part) => (tree[part] ? spelled(tree[part]) : '')).join()})`;
};

/** Every node in a tree, itself first. */
export function* nodes(tree) {
  yield tree;
  for (const part of parts) if (tree[part]) yield* nodes(tree[part]);
}
/** Changes a tree from the inside out. */
export const rewrite = (tree, change) => change(mapParts(tree, (part) => rewrite(part, change)));

const gcd = (a, b) => (b ? gcd(b, a % b) : a < 0n ? -a : a);
/** The fraction { n, d } that plain arithmetic comes to, or null if the tree is anything else. */
export function asFraction(tree) {
  const make = (n, d) => {
    if (d === 0n) return null;
    const shared = gcd(n, d) * (d < 0n ? -1n : 1n);
    return { n: n / shared, d: d / shared };
  };
  if (tree.type === 'number') {
    const [before, after = ''] = tree.text.split('.');
    return make(BigInt(before + after), 10n ** BigInt(after.length));
  }
  if (tree.type === 'group') return asFraction(tree.inside);
  if (tree.type === 'negate') {
    const inside = asFraction(tree.inside);
    return inside && { n: -inside.n, d: inside.d };
  }
  if (!['add', 'subtract', 'multiply', 'divide'].includes(tree.type)) return null;
  const [a, b] = [asFraction(tree.left), asFraction(tree.right)];
  if (!a || !b) return null;
  if (tree.type === 'multiply') return make(a.n * b.n, a.d * b.d);
  if (tree.type === 'divide') return make(a.n * b.d, a.d * b.n);
  return make(a.n * b.d + (tree.type === 'add' ? 1n : -1n) * b.n * a.d, a.d * b.d);
}
