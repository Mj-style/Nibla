// Turns exact values into the LaTeX a student would write: \frac{1+\sqrt{5}}{2}.
import * as p from './polynomial.mjs';
import * as q from './rational.mjs';
import { typedFunction } from './read.mjs';

/** Joins pieces so that they can't be read as something else. */
export const join = (pieces) =>
  pieces.reduce((text, piece) => {
    if (/\\[a-zA-Z]+$/.test(text) && /^[a-zA-Z]/.test(piece)) return `${text} ${piece}`; // \pi x
    if (typedFunction(text + piece)) return `${text}\\cdot ${piece}`; // l times n is not ln
    return text + piece;
  }, '');

function atomPower(atom, { n, d }) {
  if (n === 1n && d === 1n) return atom;
  if (n === 1n && d === 2n) return `\\sqrt{${atom}}`;
  return `${atom}^{${d === 1n ? n : `\\frac{${n}}{${d}}`}}`;
}

/** A whole number times a product, without its sign. */
function writeTerm(size, m) {
  const roots = new Map();
  for (const [atom, { n, d }] of m) if (/^\d/.test(atom)) roots.set(d, (roots.get(d) ?? 1n) * BigInt(atom) ** n);
  const pieces = [
    ...[...roots].map(([index, inside]) => (index === 2n ? `\\sqrt{${inside}}` : `\\sqrt[${index}]{${inside}}`)),
    ...m.filter(([atom]) => !/^\d/.test(atom)).map(([atom, power]) => atomPower(atom, power)),
  ];
  return join(size === 1n && pieces.length ? pieces : [String(size), ...pieces]);
}

const writeSum = (terms, write) =>
  terms
    .map(({ c, m }, i) => (c.n < 0n ? '-' : i ? '+' : '') + write(q.rational(q.abs(c.n), c.d), m))
    .join('')
    .replace(/(\d)e(?=[+-]\d)/g, '$1\\cdot e'); // 2e-3 could be 0.002
/** Reading order, except that 3-2y reads better than -2y+3. */
function inOrder(polynomial) {
  const [first, second, ...rest] = p.ordered(polynomial);
  return second && !rest.length && first.c.n < 0n && second.c.n > 0n ? [second, first] : p.ordered(polynomial);
}
const fraction = (top, bottom) => (bottom === '1' ? top : `\\frac{${top}}{${bottom}}`);
const writeWhole = (polynomial) => writeSum(inOrder(polynomial), (c, m) => writeTerm(c.n, m));

export function write({ top, bottom }) {
  if (p.isZero(top)) return '0';
  // 3 - z/2 reads better than (6 - z)/2 when there are letters and nothing to divide them by.
  if (p.asRational(bottom) && p.hasLetters(top)) {
    return writeSum(inOrder(top), (c, m) => fraction(writeTerm(c.n, m), String(c.d)));
  }
  const shared = q.rational(p.terms(top).reduce((l, { c }) => q.lcm(l, c.d), 1n));
  const negative = p.terms(top).every(({ c }) => c.n < 0n);
  const sized = p.scale(top, negative ? q.negate(shared) : shared);
  const below = writeWhole(p.scale(bottom, shared));
  if (below === '1') return writeWhole(p.scale(top, shared));
  return `${negative ? '-' : ''}${fraction(writeWhole(sized), below)}`;
}

/** A matrix in the brackets it was written with. `texts` are its entries, row by row. */
export function writeMatrix({ rows, style }, texts) {
  const width = rows[0].length;
  const body = rows.map((_, i) => texts.slice(i * width, (i + 1) * width).join('&')).join('\\\\');
  const { kind, columns, open, close } = style;
  // The bar of an augmented matrix only makes sense while it has the same columns.
  const fits = !columns || columns.replaceAll('|', '').length === width;
  const name = fits ? kind : 'matrix';
  const block = `\\begin{${name}}${fits && columns ? `{${columns}}` : ''}${body}\\end{${name}}`;
  return open ? `\\left${open}${block}\\right${close}` : block;
}
