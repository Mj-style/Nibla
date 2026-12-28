// Works a tree out with ordinary decimals, and keeps track of how far off each one could be.
//
// This shares no code with Compute Engine, so it can check what Compute Engine says.
import { asFraction } from './tree.mjs';

const rounding = 2 ** -51;
const nothing = { value: NaN, error: NaN };
const rounded = (value, error) => (Number.isFinite(value) && Number.isFinite(error) ? { value, error: error + Math.abs(value) * rounding } : nothing);
/** Too close to zero to tell from zero. */
const vanishes = ({ value, error }) => Math.abs(value) <= error;

function divide(a, b) {
  if (vanishes(b)) return nothing;
  const value = a.value / b.value;
  return rounded(value, (a.error + Math.abs(value) * b.error) / (Math.abs(b.value) - b.error));
}

/** Whether a number is known well enough for the simple error formulas, which only hold for small errors. */
const isRough = ({ value, error }) => error > 1e-6 * Math.max(1, Math.abs(value)) || !Number.isFinite(value);

function toPower(base, exponent, exact) {
  const { value: b, error } = base;
  if (exact?.d === 1n && exact.n > 0n) {
    // Always has a value, however close to 0 the base is.
    const n = Number(exact.n);
    const value = b ** n;
    return rounded(value, n * error * (Math.abs(b) + error) ** (n - 1) + Math.abs(value) * n * rounding);
  }
  if (exact) {
    const n = Number(exact.n);
    const d = Number(exact.d);
    if (vanishes(base)) return n > 0 && (b >= 0 || d % 2) ? rounded(0, (2 * error) ** (n / d)) : nothing;
    if (b < 0 && d % 2 === 0) return nothing;
    // Real roots only, as in the rest of the calculator: the cube root of -8 is -2.
    const value = Math.abs(b) ** (n / d) * (b < 0 && n % 2 ? -1 : 1);
    // How far off the power can be when the base is off by a part of itself, however big that part is.
    const spread = Math.expm1(-Math.abs(n / d) * Math.log1p(-error / Math.abs(b)));
    return rounded(value, Math.abs(value) * (spread + (Math.abs(n / d) + 1) * rounding));
  }
  if (b <= error || error > 1e-6 * b || isRough(exponent)) return nothing;
  const value = b ** exponent.value;
  return rounded(value, Math.abs(value) * ((Math.abs(exponent.value) * error) / (b - error) + (Math.abs(Math.log(b)) + 1) * exponent.error + rounding));
}

const inside = (x, low, high) => x.value - x.error > low && x.value + x.error < high;
const functions = {
  sin: (x) => rounded(Math.sin(x.value), x.error),
  cos: (x) => rounded(Math.cos(x.value), x.error),
  tan: (x) => divide(functions.sin(x), functions.cos(x)),
  sec: (x) => divide({ value: 1, error: 0 }, functions.cos(x)),
  csc: (x) => divide({ value: 1, error: 0 }, functions.sin(x)),
  cot: (x) => divide(functions.cos(x), functions.sin(x)),
  arcsin: (x) => {
    if (Math.abs(x.value) - x.error > 1) return nothing;
    const within = Math.max(-1, Math.min(1, x.value));
    return rounded(Math.asin(within), inside(x, -1, 1) ? x.error / Math.sqrt((1 - Math.abs(within)) * (1 + Math.abs(within))) + Math.sqrt(x.error) * (Math.abs(within) > 0.999999 ? 1 : 0) : 2 * Math.sqrt(x.error));
  },
  arccos: (x) => {
    const { value, error } = functions.arcsin(x);
    return rounded(Math.PI / 2 - value, error + rounding);
  },
  arctan: (x) => rounded(Math.atan(x.value), x.error),
  sinh: (x) => rounded(Math.sinh(x.value), x.error * Math.cosh(x.value)),
  cosh: (x) => rounded(Math.cosh(x.value), x.error * Math.cosh(x.value)),
  tanh: (x) => rounded(Math.tanh(x.value), x.error),
  ln: (x) => (x.value > x.error ? rounded(Math.log(x.value), x.error / (x.value - x.error)) : nothing),
};

/** { value, error } of a tree, where `letters` maps names to numbers. The value is NaN where it has none, or can't be told. */
export function workOut(tree, letters = {}) {
  const work = (node) => workOut(node, letters);
  switch (tree.type) {
    case 'number':
      return rounded(Number(tree.text), 0);
    case 'letter':
      return tree.name in letters ? { value: letters[tree.name], error: 0 } : nothing;
    case 'constant':
      return rounded(tree.name === 'e' ? Math.E : Math.PI, 0);
    case 'group':
      return work(tree.inside);
    case 'negate': {
      const { value, error } = work(tree.inside);
      return { value: -value, error };
    }
    case 'add':
    case 'subtract': {
      const [a, b] = [work(tree.left), work(tree.right)];
      return rounded(tree.type === 'add' ? a.value + b.value : a.value - b.value, a.error + b.error);
    }
    case 'multiply': {
      const [a, b] = [work(tree.left), work(tree.right)];
      return rounded(a.value * b.value, Math.abs(a.value) * b.error + Math.abs(b.value) * a.error + a.error * b.error);
    }
    case 'divide':
      return divide(work(tree.left), work(tree.right));
    case 'power':
      return toPower(work(tree.base), work(tree.exponent), asFraction(tree.exponent));
    case 'root': {
      const index = tree.index ? asFraction(tree.index) : { n: 2n, d: 1n };
      return index?.d === 1n && index.n > 1n ? toPower(work(tree.inside), null, { n: 1n, d: index.n }) : nothing;
    }
    case 'absolute': {
      const { value, error } = work(tree.inside);
      return { value: Math.abs(value), error };
    }
    case 'factorial': {
      const n = asFraction(tree.inside);
      if (n?.d !== 1n || n.n < 0n || n.n > 170n) return nothing;
      let value = 1;
      for (let i = 2; i <= Number(n.n); i++) value *= i;
      return rounded(value, value * Number(n.n) * rounding);
    }
    case 'function': {
      const x = work(tree.inside);
      if (tree.name === 'log') return divide(functions.ln(x), functions.ln(work(tree.base)));
      return !isRough(x) ? functions[tree.name](x) : nothing;
    }
  }
  return nothing;
}
