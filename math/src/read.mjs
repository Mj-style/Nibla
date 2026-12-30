// Reads LaTeX into a tree, and refuses anything it isn't sure about.
//
// Every node has `at`, its place in the LaTeX, so a problem can point at the
// symbol that caused it. Math with two common meanings, such as 6/2(1+2), is
// refused as `ambiguous` instead of guessed.
//
// Functions such as \sin, derivatives and integrals are only read when `calculus`
// is asked for. The step checker doesn't ask, so it stays quiet about them.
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
const named = /^\\(?:sin|cos|tan|sec|csc|cot|arcsin|arccos|arctan|sinh|cosh|tanh|ln|log|exp)$/;
// Letters that usually vary. In \sin kx the k is a constant, but \sin xy could be read in two ways.
const varies = /^(?:[r-z]|\\(?:var)?(?:theta|phi))(?:_|$)/;
const mostDerivatives = 10;
const deepest = 60;
const longest = 5000;

class Reader {
  constructor(latex, { calculus = false, forIntegral = false } = {}) {
    if (latex.length > longest) throw new Problem('too-big', 'too long');
    this.latex = latex;
    const typed = typedFunction(latex);
    if (typed) throw new Problem('ambiguous', `${typed[0]} could be a function or letters`, [typed.index, typed.index + typed[0].length]);
    const power = latex.match(/\d[eE][+-]?\d/);
    if (power) throw new Problem('ambiguous', 'a power of ten, or the number e', [power.index, power.index + power[0].length]);
    // Space before a dx means nothing. Anywhere else, it may stand between two problems.
    const spacedOut = calculus && latex.includes('\\int');
    this.tokens = [...latex.matchAll(token)]
      // \\[4pt] is a new row with some space, and \left | is \left|.
      .map((m) => ({ text: m[0].startsWith('\\\\') ? '\\\\' : m[0].replace(/\s+(?=\|)/, ''), at: [m.index, m.index + m[0].length] }))
      .filter(({ text }) => !skipped.test(text) && !(spacedOut && /^\\q?quad$/.test(text)));
    this.next = 0;
    this.depth = 0;
    this.bars = [];
    this.calculus = calculus;
    this.derivatives = 0;
    // The integral each open bracket is directly inside of, or null. `variable` is set once its dx has been read.
    this.integrals = [null];
    if (calculus) this.renameSpecial();
    // Next to an integral, dx outside of it is a mistake or a misreading, not d times x.
    this.watchesD = calculus && (forIntegral || latex.includes('\\int'));
  }

  /** Makes \mathrm{d} one symbol, which can only be the d of dx, and reads MathLive's names for d and e. */
  renameSpecial() {
    for (const one of this.tokens) {
      if (one.text === '\\differentialD') one.text = '\\mathrm{d}';
      if (one.text === '\\exponentialE') one.text = 'e';
    }
    for (let i = this.tokens.length - 2; i >= 0; i--) {
      const [first, second, , last = second] = this.tokens.slice(i, i + 4);
      if (first.text === '\\mathrm' && second.text === 'd') {
        this.tokens.splice(i, 2, { text: '\\mathrm{d}', at: [first.at[0], second.at[1]] });
        continue;
      }
      if (this.tokens.slice(i, i + 4).map(({ text }) => text).join('') !== '\\mathrm{d}') continue;
      this.tokens.splice(i, 4, { text: '\\mathrm{d}', at: [first.at[0], last.at[1]] });
    }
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
    while ((this.peek() === '+' || this.peek() === '-') && !this.integrals.at(-1)?.variable) {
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
      if (this.integrals.at(-1)?.variable) return left; // its dx was in a fraction, as in \frac{dx}{x}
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
    if (this.atDifferential()) return false;
    if (this.calculus && (named.test(text) || text === '\\int')) return true;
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
    if (this.atDifferential()) return this.impliedOne();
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
    if (this.calculus) this.checkBarePower(base, start);
    const transposed = this.transposed();
    const exponent = transposed ? null : this.argument();
    if (this.peek() === '^' || this.peek() === '!') this.fail('ambiguous', 'use brackets to say what comes first');
    return transposed ? this.node('transpose', start, { inside: base }) : this.node('power', start, { base, exponent });
  }

  /** Refuses e^2x, e^kt and x^1/2, where the power looks longer while typing than LaTeX makes it. */
  checkBarePower(base, start) {
    const [text, after] = [this.peek() ?? '', this.tokens[this.next + 1]];
    const isLetter = (one) => /^[a-zA-Z]$/.test(one ?? '') || one === '\\pi' || greek.test(one ?? '');
    const longer = base.name === 'e' && (/^\d/.test(text) || isLetter(text)) && isLetter(after?.text) && !this.differentialAt(this.next + 1);
    if (longer || (text === '1' && after?.text === '/')) this.fail('ambiguous', 'use braces to say what is in the power', [start, after.at[1]]);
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
  argument(sameIntegral = false) {
    const text = this.peek();
    if (text === '{') return this.inside('{', '}', sameIntegral);
    if (text === undefined) this.fail('unreadable', 'something is missing');
    // LaTeX shows x^10 as x to the 1, then 0, which is hardly ever what the writer means.
    if (/^[\d.]{2}/.test(text)) this.fail('ambiguous', 'put braces around the number');
    if (/^\d$/.test(text)) return this.number();
    if (/^[a-zA-Z]$/.test(text) || text === '\\pi' || greek.test(text)) return this.letter();
    return this.fail('unreadable', 'put braces around this');
  }

  inside(open, close, sameIntegral = false) {
    this.expect(open);
    this.bars.push(open === '|');
    // A dx inside brackets doesn't end the integral around them, unless it is on top of a fraction.
    this.integrals.push(sameIntegral ? this.integrals.at(-1) : null);
    const sum = this.sum();
    if (sameIntegral && this.atDifferential()) {
      if (sum.type === 'add' || sum.type === 'subtract') this.fail('ambiguous', 'use brackets to say what is multiplied by dx', [sum.at[0], this.here()[1]]);
      this.differential();
    }
    this.integrals.pop();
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
    if (this.watchesD && text === 'd' && (/^[a-zA-Z]$/.test(this.peek() ?? '') || greek.test(this.peek() ?? ''))) {
      this.fail('ambiguous', 'd times a letter, or the end of an integral', [at[0], this.here()[1]]);
    }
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
    if (this.calculus && named.test(text)) return this.function(start);
    if (this.calculus && text === '\\int') return this.integral(start);
    return this.stray();
  }

  // ---- Functions, derivatives and integrals, only read when `calculus` is asked for ----

  /** \sin(x), \sin^{2}(x), \sin 2x, \ln|x| or \log_{2}(x). */
  function(start) {
    const name = this.take().text.slice(1);
    let base = null;
    let power = null;
    if (name === 'log') {
      // In calculus \log is often the natural logarithm, and on a calculator it's base 10.
      if (this.peek() !== '_') this.fail('ambiguous', 'write \\ln or \\log_{10}', [start, this.here()[0]]);
      this.take();
      base = this.argument();
    }
    if (this.peek() === '^') {
      this.take();
      power = this.argument();
      const inverse = power.type === 'negate' && power.inside.text === '1';
      if (inverse) this.fail('ambiguous', 'the inverse function, or 1 over it', [start, power.at[1]]);
      if (power.type !== 'number' || !/^\d+$/.test(power.text) || name === 'exp') this.fail('unsupported', 'this power of a function', power.at);
    }
    const inside = this.functionArgument(start);
    if (this.peek() === '^' || this.peek() === '!') this.fail('ambiguous', 'a power of the function, or of what is inside it', [start, this.here()[1]]);
    if (name === 'exp') return this.node('power', start, { base: { type: 'constant', at: [start, start + 4], name: 'e' }, exponent: inside });
    const node = this.node('function', start, { name, inside, ...(base && { base }) });
    return power ? this.node('power', start, { base: node, exponent: power }) : node;
  }

  functionArgument(start) {
    const text = this.peek();
    if (['(', '[', '\\{', '|', '\\left|', '\\lvert'].includes(text)) return this.atom();
    const first = this.here()[0];
    let inside;
    if (text === '{' || text === '\\sqrt' || /^\\[dt]?frac$/.test(text ?? '')) {
      inside = this.atom();
      if (inside.type === 'add' || inside.type === 'subtract') this.fail('ambiguous', 'use brackets after the function', [start, inside.at[1]]);
    } else inside = this.shortProduct(first);
    // \sin x \cos x is clear, but \sin x(x+1) and \sin x/2 aren't.
    const times = ['*', '\\cdot', '\\times', '/'].includes(this.peek());
    const following = this.tokens[this.next + (times ? 1 : 0)]?.text;
    const unclear = times || this.peek() === '\\div' || this.startsFactor(this.peek());
    // In physics, \cos \omega t+\phi often means \cos(\omega t+\phi).
    if (/^[+-]$/.test(this.peek() ?? '') && /^\\(?:(?:var)?(?:phi|theta)|delta|alpha)$/.test(this.tokens[this.next + 1]?.text ?? '')) {
      this.fail('ambiguous', 'use brackets after the function', [start, this.tokens[this.next + 1].at[1]]);
    }
    if (unclear && !named.test(following ?? '')) this.fail('ambiguous', 'use brackets after the function', [start, this.here()[1]]);
    return inside;
  }

  /** What a function without brackets takes: a number, constants and at most one letter that varies, as in \sin 2\pi kx^{2}. */
  shortProduct(start) {
    let product = null;
    for (;;) {
      const text = this.peek() ?? '';
      const isNumber = /^\.?\d/.test(text);
      const isLetter = /^[a-zA-Z]$/.test(text) || text === '\\pi' || greek.test(text);
      if (this.atDifferential() || !(isLetter || (isNumber && !product))) break;
      const part = isNumber ? this.number() : this.letter();
      // \ln e^{x} is clear, but \sin 2e isn't.
      if (part.name === 'e' && product) this.fail('ambiguous', 'use brackets after the function', part.at);
      const last = part.name === 'e' || this.peek() === '^' || varies.test(part.name ?? '');
      let factor = part;
      if (this.peek() === '^') {
        this.take();
        factor = this.node('power', part.at[0], { base: part, exponent: this.argument() });
      }
      product = product ? this.node('multiply', start, { left: product, right: factor }) : factor;
      if (last) break;
    }
    return product ?? this.fail(this.peek() === undefined || this.atDifferential() ? 'unreadable' : 'ambiguous', 'use brackets after the function');
  }

  /** Whether the token at `index` is the d of a dx that could end the integral being read. */
  differentialAt(index) {
    const integral = this.integrals.at(-1);
    const [d, letter] = [this.tokens[index]?.text, this.tokens[index + 1]?.text ?? ''];
    return Boolean(integral) && !integral.variable && (d === 'd' || d === '\\mathrm{d}') && (/^[a-zA-Z]$/.test(letter) || greek.test(letter));
  }
  atDifferential = () => this.differentialAt(this.next);

  differential() {
    this.take();
    const letter = this.letter();
    if (letter.type !== 'letter') this.fail('unreadable', 'not something to integrate over', letter.at);
    this.integrals.at(-1).variable = letter.name;
  }

  /** The 1 that isn't written in \int dx and \frac{dx}{x}. */
  impliedOne() {
    const [before, sign] = [this.tokens[this.next - 1], this.tokens[this.next - 2]];
    const { first } = this.integrals.at(-1);
    const starts = (index, token) => index === first || token?.text === '{';
    if (!starts(this.next, before) && !(before.text === '-' && starts(this.next - 1, sign))) this.fail('unreadable', 'something is missing');
    const [at] = this.here();
    return { type: 'number', at: [at, at], text: '1' };
  }

  integral(start) {
    if (this.integrals.some(Boolean)) this.fail('unsupported', 'an integral inside another');
    this.take();
    if (this.peek() === '\\limits') this.take();
    const bounds = {};
    while (this.peek() === '_' || this.peek() === '^') {
      const which = this.take().text === '_' ? 'from' : 'to';
      if (bounds[which]) this.fail('unreadable', 'two limits in the same place');
      bounds[which] = this.bound();
    }
    if (Boolean(bounds.from) !== Boolean(bounds.to)) this.fail('unreadable', 'a limit is missing');
    this.integrals.push({ variable: null, first: this.next });
    const inside = this.sum();
    const inFraction = Boolean(this.integrals.at(-1).variable);
    if (inFraction && (inside.type === 'add' || inside.type === 'subtract')) this.fail('ambiguous', 'use brackets to say what is multiplied by dx', inside.at);
    if (!inFraction) {
      if (!this.atDifferential()) this.fail('unreadable', 'dx is missing');
      this.differential();
    }
    const { variable } = this.integrals.pop();
    // Nothing may be multiplied on after the dx, because it could belong inside.
    if (['*', '\\cdot', '\\times', '/', '\\div', '^', '!'].includes(this.peek()) || this.startsFactor(this.peek())) {
      this.fail('ambiguous', 'inside the integral, or multiplied by it', [start, this.here()[1]]);
    }
    return this.node('integral', start, { inside, variable, from: bounds.from ?? null, to: bounds.to ?? null });
  }

  /** A limit of an integral, which may be infinite. */
  bound() {
    const start = this.here()[0];
    const braces = this.peek() === '{' ? 1 : 0;
    const signed = /^[+-]$/.test(this.tokens[this.next + braces]?.text ?? '') ? 1 : 0;
    if (this.tokens[this.next + braces + signed]?.text !== '\\infty') return this.argument();
    const negative = signed && this.tokens[this.next + braces].text === '-';
    this.next += braces + signed + 1;
    if (braces) this.expect('}');
    return this.node('infinity', start, { negative: Boolean(negative) });
  }

  /** The variable and order of \frac{d}{dx} or \frac{d^{2}}{dx^{2}}, if that is what comes next. */
  derivativeSign() {
    const ahead = this.tokens.slice(this.next, this.next + 20);
    const power = '(?: \\^ (?:(\\d)|\\{ (\\d+) \\}))?';
    const d = '(?:d|\\\\mathrm\\{d\\})';
    const sign = new RegExp(`^\\{ ${d}${power} \\} \\{ ${d} (\\\\?[a-zA-Z]+)( _ (?:\\w|\\{ \\w+ \\}))?${power} \\}`);
    const found = ahead.map(({ text }) => text).join(' ').match(sign);
    if (!found) return null;
    const [text, top, topBraces, letter, below, bottom, bottomBraces] = found;
    const order = Number(top ?? topBraces ?? 1);
    if (order !== Number(bottom ?? bottomBraces ?? 1) || order < 1) return null;
    if (!(/^[a-zA-Z]$/.test(letter) || greek.test(letter)) || letter === 'e' || letter === 'i') return null;
    this.next += text.split(' ').length;
    return { order, variable: below ? `${letter}_{${below.replace(/[_{} ]/g, '')}}` : letter };
  }

  derivative(start, { order, variable }) {
    this.derivatives += order;
    if (this.derivatives > mostDerivatives) this.fail('too-big', 'too many derivatives');
    const open = this.peek();
    let inside;
    if (open === '(' || open === '[' || open === '\\{') {
      const first = this.here()[0];
      inside = this.factor();
      // \frac{d}{dx}(x+1)^{2} is how people write the derivative of a power, but [ ] are there to end it.
      const unclear = (open !== '(' && inside.type !== 'group') || ['*', '\\cdot', '\\times', '/', '\\div'].includes(this.peek()) || this.startsFactor(this.peek());
      // Many people mean all of (x-2)^{2}+3.
      const runsOn = inside.type === 'power' && /^[+-]$/.test(this.peek() ?? '');
      if (unclear || runsOn) this.fail('ambiguous', 'use one pair of brackets around everything to differentiate', [first, this.here()[1]]);
    } else {
      inside = this.signed(() => this.product());
      const { left, right } = inside.type === 'multiply' ? inside : {};
      const another = left && [left, right].some((side) => side.type === 'derivative');
      if (another || this.peek() === '+' || this.peek() === '-') this.fail('ambiguous', 'use brackets around everything to differentiate', [start, this.here()[1]]);
    }
    return this.node('derivative', start, { inside, variable, order });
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
    const sign = this.calculus && this.derivativeSign();
    if (sign) return this.derivative(start, sign);
    // \frac12 is one half in LaTeX.
    const both = this.tokens[this.next];
    if (/^\d\d$/.test(both?.text ?? '')) {
      const [from] = both.at;
      this.tokens.splice(this.next, 1, { text: both.text[0], at: [from, from + 1] }, { text: both.text[1], at: [from + 1, from + 2] });
    }
    const pending = this.integrals.at(-1) && !this.integrals.at(-1).variable;
    const left = this.argument(true);
    const right = this.argument();
    if (pending && this.integrals.at(-1).variable && lettersIn(right).has('d')) this.fail('unsupported', 'derivatives', [start, right.at[1]]);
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

/**
 * One line of math as a list of lines, because a system holds several.
 * With { calculus: true } it also reads functions, derivatives and integrals.
 */
export function read(latex, options) {
  const reader = new Reader(latex, options);
  return /^\\begin\{(?:cases|aligned|align\*?)\}$/.test(reader.peek() ?? '') ? reader.system() : [reader.line()];
}

/** Every letter in a tree, even one that later cancels out. */
export function lettersIn(tree) {
  if (tree === null || typeof tree !== 'object') return new Set();
  if (tree.type === 'letter') return new Set([tree.name]);
  return new Set(Object.values(tree).flatMap((part) => [...lettersIn(part)]));
}
