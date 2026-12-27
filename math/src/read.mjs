// Reads LaTeX into a tree, and refuses anything it isn't sure about.
//
// Every node has `at`, its place in the LaTeX, so a problem can point at the
// symbol that caused it. Math with two common meanings, such as 6/2(1+2), is
// refused as `ambiguous` instead of guessed.
import { Problem } from './problem.mjs';

const token = /\\\\\s*\[[\d.]+\s*[a-z]{2}\]|\\(?:left|right)\s*\||\\(?:begin|end)\{[a-zA-Z]+\*?\}|\\[a-zA-Z]+|\\.|\d+\.\d+|\.\d+|\d+|\s+|[\s\S]/g;
const skipped = /^(?:\s+|~|\\[,;:!> ]|\\displaystyle|\\left|\\right)$/;
const relations = { '=': '=', '<': '<', '>': '>', '\\le': '<=', '\\leq': '<=', '\\ge': '>=', '\\geq': '>=', '\\ne': '!=', '\\neq': '!=', '\\approx': '~' };
const greek =
  /^\\(?:(?:var)?(?:epsilon|theta|rho|phi|sigma)|alpha|beta|gamma|delta|zeta|eta|iota|kappa|lambda|mu|nu|xi|tau|chi|psi|omega|Gamma|Delta|Theta|Lambda|Xi|Phi|Psi|Omega)$/;
// Function names typed without a backslash, which would otherwise read as letters multiplied together.
const word = /sin|cos|tan|sec|csc|cot|log|ln|sqrt|(?:exp|det|lim|max|min|abs|mod|tr)(?=\s*\()|\b(?:det|tr)(?=\s)|\b(?:or|and|mod|rank|trace|adj|cof|null|ker|rref)\b|\b(?:let|so)(?=\s)/;
/** The first function name in some LaTeX that lacks a backslash. Commands and small labels, as in V_{tank}, don't count. */
export const typedFunction = (latex) =>
  latex.replace(/\\\\|\\(?:begin|end)\{\w+\*?\}|\\[a-zA-Z]+|_\{\w*\}/g, (skip) => '_'.repeat(skip.length).replace(/^_|_$/g, ' ')).match(word);
const functions = /^(?:[fghFGH]|\\(?:var)?phi|\\psi|\\Gamma)(?:_|$)/;
const closers = { '(': ')', '[': ']', '\\{': '\\}', '|': '|', '\\left|': '\\right|', '\\lvert': '\\rvert' };
const deepest = 60;
const longest = 5000;

class Reader {
  constructor(latex) {
    if (latex.length > longest) throw new Problem('too-big', 'too long');
    this.latex = latex;
    const typed = typedFunction(latex);
    if (typed) throw new Problem('ambiguous', `${typed[0]} could be a function or letters`, [typed.index, typed.index + typed[0].length]);
    const power = latex.match(/\d[eE][+-]?\d/);
    if (power) throw new Problem('ambiguous', 'a power of ten, or the number e', [power.index, power.index + power[0].length]);
    this.tokens = [...latex.matchAll(token)]
      // \\[4pt] is a new row with some space, and \left | is \left|.
      .map((m) => ({ text: m[0].startsWith('\\\\') ? '\\\\' : m[0].replace(/\s+(?=\|)/, ''), at: [m.index, m.index + m[0].length] }))
      .filter(({ text }) => !skipped.test(text));
    this.next = 0;
    this.depth = 0;
    this.bars = [];
  }

  peek = () => this.tokens[this.next]?.text;
  here = () => this.tokens[this.next]?.at ?? [this.latex.length, this.latex.length];
  take = () => this.tokens[this.next++];
  fail(code, detail, at = this.here()) {
    throw new Problem(code, detail, at);
  }
  expect(text) {
    if (this.peek() !== text) this.fail('unreadable', `expected ${text}`);
    return this.take();
  }
  node(type, start, more) {
    return { type, at: [start, this.tokens[this.next - 1].at[1]], ...more };
  }

  /** A line: sides with relations between them. A side is null if the line starts or ends with a relation. */
  line(ends = [undefined]) {
    const start = this.here()[0];
    const sides = [];
    const signs = [];
    // In a system, & lines up the relations. Anywhere else it means something we can't read.
    const skipAlign = () => ends.includes('\\\\') && this.peek() === '&' && this.take();
    skipAlign();
    for (;;) {
      const empty = this.peek() in relations || ends.includes(this.peek());
      sides.push(empty ? null : this.sum());
      if (this.tokens[this.next + 1]?.text in relations) skipAlign();
      if (!(this.peek() in relations)) break;
      signs.push(relations[this.take().text]);
      skipAlign();
    }
    if (!ends.includes(this.peek())) this.stray();
    if (sides.slice(1, -1).includes(null) || (sides.length === 1 && !sides[0])) this.fail('unreadable', 'something is missing');
    return this.node('line', start, { sides, signs });
  }

  /** Complains about a token that can't stand where it is. */
  stray() {
    const text = this.peek();
    if (text === undefined || '+-*/^_=.)]}!&'.includes(text) || /^\\(?:\\|end)/.test(text)) this.fail('unreadable', 'unfinished or misplaced');
    this.fail('unsupported', `${text} isn't supported yet`);
  }

  sum() {
    if (++this.depth > deepest) this.fail('too-big', 'too many brackets inside each other');
    const start = this.here()[0];
    let left = this.signed(() => this.product());
    while (this.peek() === '+' || this.peek() === '-') {
      const type = this.take().text === '+' ? 'add' : 'subtract';
      const right = this.signed(() => this.product());
      left = this.node(type, start, { left, right });
    }
    this.depth -= 1;
    return left;
  }

  /** One plus or minus in front of something, so -2^2 is -4. */
  signed(read) {
    const start = this.here()[0];
    if (this.peek() !== '+' && this.peek() !== '-') return read();
    const { text } = this.take();
    const inside = read();
    return text === '+' ? inside : this.node('negate', start, { inside });
  }

  product() {
    const start = this.here()[0];
    let left = this.factor();
    let last = left; // the factor just before the next one
    let afterDivide = false;
    for (;;) {
      const text = this.peek();
      if (['*', '\\cdot', '\\times', '/', '\\div'].includes(text)) {
        this.take();
        afterDivide = text === '/' || text === '\\div';
        const right = this.signed(() => this.factor());
        last = right;
        left = afterDivide ? this.division(start, left, right) : this.node('multiply', start, { left, right });
      } else if (this.startsFactor(text)) {
        if (afterDivide) this.fail('ambiguous', 'only the first part, or all of it, could be under the division', [start, this.here()[1]]);
        const before = this.tokens[this.next - 1];
        const spot = this.next;
        const right = this.factor();
        this.checkNeighbors(before, last, spot, right, left === last);
        last = right;
        left = this.node('multiply', start, { left, right });
      } else return left;
    }
  }

  startsFactor(text) {
    if (text === undefined || text === '|') return text === '|' && !this.bars.at(-1);
    return text === '\\left|' || /^(?:\d|\.\d|[a-zA-Z(]|\[|\\\{|\\(?:lvert|[dt]?frac|sqrt|pi|det|begin.*)$)/.test(text) || greek.test(text);
  }

  /** Two things side by side usually multiply, but not always. */
  checkNeighbors(before, last, spot, right, isFirst) {
    const { text, at } = this.tokens[spot];
    const between = [before.at[0], right.at[1]];
    if (/^[\d.]/.test(text) && /^(?:[\d.a-zA-Z]|\\[a-zA-Z])/.test(before.text)) {
      this.fail('ambiguous', 'a number after this could be a power, a decimal or a product', between);
    }
    while (right.type === 'power') right = right.base;
    if (/^\d/.test(before.text) && right.type === 'divide' && right.left.type === 'number' && right.right.type === 'number') {
      this.fail('ambiguous', 'a mixed number or a product', between);
    }
    // |a|b|c| could also have |b| inside the outer bars.
    if (before.text === '|' && text !== '|' && this.tokens.slice(spot).some((t) => t.text === '|')) {
      this.fail('ambiguous', 'use \\left| and \\right| to say which bars go together', between);
    }
    if (last.type === 'power') last = last.base;
    // x(t), x(0) and y(0) are likely functions, but 2x(3) and 2xy(x+y) aren't.
    const inside = right.inside?.type === 'negate' ? right.inside.inside : right.inside;
    const single = inside?.type === 'letter' || (inside?.type === 'number' && (isFirst || /^y(?:_|$)/.test(last.name)));
    const isCall = last.type === 'letter' && text === '(' && (functions.test(last.name) || single);
    if (isCall) this.fail('ambiguous', 'a function or a product', [last.at[0], at[1]]);
  }

  factor() {
    const start = this.here()[0];
    if (/^\\(?:Delta|delta)$/.test(this.peek() ?? '') && /^(?:[a-zA-Z]|\\[a-zA-Z]+)$/.test(this.tokens[this.next + 1]?.text ?? '')) {
      this.fail('unsupported', 'a change in something');
    }
    let base = this.atom();
    if (this.peek() === '!') {
      this.take();
      if (this.peek() === '!') this.fail('unsupported', 'double factorials');
      base = this.node('factorial', start, { inside: base });
    }
    if (this.peek() === "'") this.fail('unsupported', 'derivatives');
    if (this.peek() === '_') this.fail('unreadable', 'only a letter can have a small number below it');
    if (this.peek() !== '^') return base;
    this.take();
    const transposed = this.transposed();
    const exponent = transposed ? null : this.argument();
    if (this.peek() === '^' || this.peek() === '!') this.fail('ambiguous', 'use brackets to say what comes first');
    return transposed ? this.node('transpose', start, { inside: base }) : this.node('power', start, { base, exponent });
  }

  /** Takes the T of a transposed matrix, if that is what comes next. */
  transposed() {
    const braces = this.peek() === '{' ? 1 : 0;
    const [mark, after] = this.tokens.slice(this.next + braces);
    if (!/^(?:T|\\top)$/.test(mark?.text ?? '') || (braces && after?.text !== '}')) return false;
    this.next += 1 + 2 * braces;
    return true;
  }

  /** What follows ^, _ or \frac: something in braces, or a single symbol. */
  argument() {
    const text = this.peek();
    if (text === '{') return this.inside('{', '}');
    if (text === undefined) this.fail('unreadable', 'something is missing');
    // LaTeX shows x^10 as x to the 1, then 0, which is hardly ever what the writer means.
    if (/^[\d.]{2}/.test(text)) this.fail('ambiguous', 'put braces around the number');
    if (/^\d$/.test(text)) return this.number();
    if (/^[a-zA-Z]$/.test(text) || text === '\\pi' || greek.test(text)) return this.letter();
    return this.fail('unreadable', 'put braces around this');
  }

  inside(open, close) {
    this.expect(open);
    this.bars.push(open === '|');
    const sum = this.sum();
    this.bars.pop();
    if (this.peek() !== close) this.stray();
    this.take();
    return sum;
  }

  number() {
    const { text, at } = this.take();
    return { type: 'number', at, text };
  }

  letter() {
    const { text, at } = this.take();
    if (text === '\\pi') return { type: 'constant', at, name: text };
    if (this.peek() === '_') {
      this.take();
      return this.subscript(text, at[0]);
    }
    if (text === 'e') return { type: 'constant', at, name: text };
    if (text === 'i') this.fail('unsupported', 'complex numbers', at);
    return { type: 'letter', at, name: text };
  }

  subscript(letter, start) {
    let below = '';
    if (this.peek() === '{') {
      this.take();
      while (/^(?:[a-zA-Z]|\d+)$/.test(this.peek() ?? '')) below += this.take().text;
      this.expect('}');
    } else if (/^(?:[a-zA-Z]|\d)$/.test(this.peek() ?? '')) below = this.take().text;
    else if (/^\d/.test(this.peek() ?? '')) this.fail('ambiguous', 'put braces around the number');
    if (!below) this.fail('unreadable', 'something is missing');
    return this.node('letter', start, { name: `${letter}_{${below}}` });
  }

  atom() {
    const start = this.here()[0];
    const text = this.peek();
    if (text === undefined) this.fail('unreadable', 'something is missing');
    if (/^\.?\d/.test(text)) return this.number();
    if (/^[a-zA-Z]$/.test(text) || text === '\\pi' || greek.test(text)) return this.letter();
    if (text === '{') return this.inside('{', '}');
    if (text in closers) {
      const inside = this.inside(text, closers[text]);
      const type = /\||vert/.test(text) ? 'absolute' : 'group';
      return this.node(type, start, { inside, open: text, close: closers[text] });
    }
    if (/^\\begin\{(?:[pbBv]?matrix|array)\}$/.test(text)) return this.matrix(start);
    if (text === '\\det') {
      this.take();
      const inside = this.factor();
      // \det AB is usually meant as \det(AB).
      if (inside.type !== 'group' && this.startsFactor(this.peek())) this.fail('ambiguous', 'use brackets after \\det', [start, this.here()[1]]);
      return this.node('determinant', start, { inside });
    }
    if (/^\\[dt]?frac$/.test(text)) return this.fraction(start);
    if (text === '\\sqrt') return this.root(start);
    return this.stray();
  }

  matrix(start) {
    const kind = this.take().text.slice(7, -1);
    const end = `\\end{${kind}}`;
    const columns = kind === 'array' ? this.columns() : undefined;
    const rows = [];
    this.bars.push(false);
    while (this.peek() !== end || !rows.length) {
      const row = [this.sum()];
      while (this.peek() === '&') {
        this.take();
        row.push(this.sum());
      }
      rows.push(row);
      if (this.peek() === '\\\\') this.take();
      else if (this.peek() !== end) this.stray();
    }
    this.bars.pop();
    this.take();
    const node = this.node('matrix', start, { rows, kind, columns });
    const width = columns?.replaceAll('|', '').length ?? rows[0].length;
    if (rows.some((row) => row.length !== width)) this.fail('unreadable', 'the rows have different lengths', node.at);
    return kind === 'vmatrix' ? { type: 'determinant', at: node.at, inside: node } : node;
  }

  /** The {cc|c} after \begin{array}. */
  columns() {
    let columns = '';
    this.expect('{');
    while (/^[lcr|]$/.test(this.peek() ?? '')) columns += this.take().text;
    this.expect('}');
    return columns;
  }

  /** A division, unless it is a derivative such as dy/dx or d(x^2)/dx. */
  division(start, left, right) {
    const text = ({ at }) => this.tokens.filter((t) => t.at[0] >= at[0] && t.at[1] <= at[1]).map((t) => t.text).join(' ');
    // A d, perhaps with a power, right before a letter or a bracket.
    const change = (part) => /(?:^| )d (?:\^ (?:\d|\{ \d \}) )?(?:\\?[a-zA-Z]+|\(|\[)(?: |$)/.test(text(part));
    const onlyD = left.name === 'd' || left.base?.name === 'd';
    if ((onlyD || change(left)) && change(right)) this.fail('unsupported', 'derivatives', [start, right.at[1]]);
    return this.node('divide', start, { left, right });
  }

  fraction(start) {
    this.take();
    // \frac12 is one half in LaTeX.
    const both = this.tokens[this.next];
    if (/^\d\d$/.test(both?.text ?? '')) {
      const [from] = both.at;
      this.tokens.splice(this.next, 1, { text: both.text[0], at: [from, from + 1] }, { text: both.text[1], at: [from + 1, from + 2] });
    }
    const left = this.argument();
    const right = this.argument();
    return this.division(start, left, right);
  }

  root(start) {
    this.take();
    let index = null;
    if (this.peek() === '[') index = this.inside('[', ']');
    const inside = this.argument();
    return this.node('root', start, { index, inside });
  }

  /** The equations in a cases or aligned block. */
  system() {
    const { text } = this.take();
    const end = text.replace('begin', 'end');
    const lines = [];
    while (this.peek() !== end) {
      if (this.peek() === undefined) this.fail('unreadable', `${end} is missing`);
      lines.push(this.line(['\\\\', end]));
      if (this.peek() === '\\\\') this.take();
    }
    this.take();
    if (this.peek() !== undefined) this.stray();
    if (!lines.length) this.fail('unreadable', 'an empty system');
    return lines;
  }
}

/** One line of math as a list of lines, because a system holds several. */
export function read(latex) {
  const reader = new Reader(latex);
  return /^\\begin\{(?:cases|aligned|align\*?)\}$/.test(reader.peek() ?? '') ? reader.system() : [reader.line()];
}

/** Every letter in a tree, even one that later cancels out. */
export function lettersIn(tree) {
  if (tree === null || typeof tree !== 'object') return new Set();
  if (tree.type === 'letter') return new Set([tree.name]);
  return new Set(Object.values(tree).flatMap((part) => [...lettersIn(part)]));
}
