// Finds derivatives and small changes written with a d, such as dx, in a line of LaTeX, without doing any math.
// The step checker and the proof checker share this rule, so they can't disagree about it.
import { tokens } from './latex.mjs';

/**
 * Every Greek letter the math reader knows (`greek` in math/src/read.mjs), and a few more. A test compares the
 * two. \pi isn't here, because d\pi is a circle's edge.
 */
export const greek =
  /^\\(?:var[a-zA-Z]+|alpha|beta|gamma|delta|epsilon|zeta|eta|theta|iota|kappa|lambda|mu|nu|xi|omicron|rho|sigma|tau|upsilon|phi|chi|psi|omega|Gamma|Delta|Theta|Lambda|Xi|Pi|Sigma|Upsilon|Phi|Psi|Omega|ell|hbar)$/;

const space = /^(?:\s|~|\\[,:;!> ]|\\(?:left|right|q?quad|(?:thin|med|thick)space|(?:display|text)style|[bB]igg?[lr]?))$/;
const fonts = 'mathrm|mathit|mathbf|mathsf|mathnormal|text|textrm|textit|operatorname|boldsymbol|bm|rm|it';

/** The symbols of a line, without spaces, fonts and \left and \right. \mathrm{d}, {d} and \differentialD are a d, and \{ is a bracket like any other. */
function symbolsOf(latex) {
  const plainD = latex.replace(new RegExp(`\\\\(?:${fonts})\\s*\\{\\s*d\\s*\\}|\\\\differentialD(?![a-zA-Z])`, 'g'), ' d ');
  const plainText = plainD.replace(new RegExp(`\\\\(?:${fonts})(?![a-zA-Z])`, 'g'), ' ');
  const roundBrackets = plainText.replace(/\\\{/g, '(').replace(/\\\}/g, ')');
  return tokens(roundBrackets).filter((token) => !space.test(token));
}

const isLetter = (symbol) => /^[a-zA-Z]$/.test(symbol) || greek.test(symbol);

/**
 * Leaves out the d(t) at the start of d(t)=60t+20, which names a function, such as the distance after a time t.
 * The checker reads it as a name too (`functionName` in math/src/checker/line.mjs).
 *
 * A function of t has a t on the right, or only numbers, as in d(t)=140. In d(u)=2x there is no u, so that is
 * more likely a small change of u with its dx forgotten. The right side always stays: d(x)=2t\,d(t) has a change there.
 */
function withoutFunctionName(latex) {
  const name = latex.match(/^\s*d\(([a-z])\)\s*(?==)/);
  if (name === null) {
    return latex;
  }
  const rest = latex.slice(name[0].length);
  const letters = symbolsOf(rest).filter(isLetter);
  if (letters.length === 0 || letters.includes(name[1])) {
    return rest;
  }
  return latex;
}

/** The same symbols without braces, except those around a power or a subscript. */
function withoutBraces(symbols) {
  const found = [];
  const kept = [];
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === '{') {
      kept.push(/^[_^]$/.test(symbols[i - 1] ?? ''));
      if (kept.at(-1)) {
        found.push('{');
      }
    } else if (symbols[i] === '}') {
      if (kept.pop()) {
        found.push('}');
      }
    } else {
      found.push(symbols[i]);
    }
  }
  return found;
}

/** Where the power after a d ends, so that d^{2}y is read like dy. Without a power, that is right after the d. */
function afterPower(symbols, at) {
  if (symbols[at] !== '^') {
    return at;
  }
  if (symbols[at + 1] === '{') {
    return symbols.indexOf('}', at) + 1;
  }
  return at + 2;
}

/**
 * Whether a small change, such as dx, d\lambda, d^{2}y or d(x^{2}), is somewhere in these symbols, which have no
 * braces. Any d counts, unless it ends there or a sign, a number, a subscript or another power comes after it.
 */
function hasChange(symbols) {
  const notChanged = /^(?:[-+*\/=<>,_^\d.)\]]|\\(?:cdot|div|pm|leq?|geq?|neq?|lor|\\))$/;
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === 'd') {
      const next = symbols[afterPower(symbols, i + 1)];
      if (next !== undefined && !notChanged.test(next)) {
        return true;
      }
    }
  }
  return false;
}

/** The symbols of one part of a fraction, from `start`: everything in a pair of braces, or one symbol. */
function partFrom(symbols, start) {
  let depth = 0;
  for (let i = start; i < symbols.length; i++) {
    if (symbols[i] === '{') {
      depth += 1;
    } else if (symbols[i] === '}') {
      depth -= 1;
    }
    if (depth === 0) {
      return symbols.slice(start, i + 1);
    }
  }
  return symbols.slice(start);
}

/** The symbols on one side of a slash. `direction` is -1 for what is before it and 1 for what is after. It ends at the next + or = or bracket. */
function besideSlash(symbols, slash, direction) {
  const found = [];
  let depth = 0;
  for (let i = slash + direction; i >= 0 && i < symbols.length; i += direction) {
    const symbol = symbols[i];
    if (depth === 0 && /^(?:[-+=<>]|\\(?:pm|leq?|geq?|neq?|lor|\\))$/.test(symbol)) {
      break;
    }
    if (/^[([{]$/.test(symbol)) {
      depth += direction;
    } else if (/^[)\]}]$/.test(symbol)) {
      depth -= direction;
    }
    if (depth < 0) {
      break;
    }
    found.push(symbol);
  }
  if (direction === -1) {
    found.reverse();
  }
  return found;
}

/**
 * Whether what is in the brackets that open at `start` shows that a d in front of them means a small change.
 *
 * d(x+1) is a product, such as a distance times a sum. But nobody puts brackets around a single term to
 * multiply it, so d(x) and d(3x) are small changes. So is d(x^{2}+1), with a power or a root of a letter in it.
 * Another d is no such letter: d(2d) and d(d^{2}-1) are products.
 */
function isChangeOf(symbols, start) {
  let depth = 0;
  let hasLetter = false;
  let hasPower = false;
  let hasSeveralTerms = false;
  for (let i = start; i < symbols.length; i++) {
    const symbol = symbols[i];
    if (/^[([{]$/.test(symbol)) {
      depth += 1;
    } else if (/^[)\]}]$/.test(symbol)) {
      depth -= 1;
    } else if (symbol !== 'd' && isLetter(symbol)) {
      hasLetter = true;
    } else if (symbol === '^' || symbol === '\\sqrt') {
      hasPower = true;
    } else if (/^(?:[-+]|\\pm)$/.test(symbol) && depth === 1 && i > start + 1) {
      hasSeveralTerms = true;
    }
    if (depth === 0) {
      break;
    }
  }
  return hasLetter && (hasPower || !hasSeveralTerms);
}

/**
 * Where the parts of fractions and roots, powers and subscripts start. Braces there belong to the command in
 * front, so \frac{3}{d}x is 3/d times x. Other braces change nothing, so 2{d}x is 2dx.
 */
function argumentStarts(symbols) {
  const starts = new Set();
  for (let i = 0; i < symbols.length; i++) {
    if (/^\\[a-z]*frac$/.test(symbols[i])) {
      const below = i + 1 + partFrom(symbols, i + 1).length;
      starts.add(i + 1);
      starts.add(below);
    } else if (symbols[i] === '\\sqrt') {
      let inside = i + 1;
      if (symbols[inside] === '[') {
        inside = symbols.indexOf(']', inside) + 1;
      }
      starts.add(inside);
    } else if (/^[_^]$/.test(symbols[i])) {
      starts.add(i + 1);
    }
  }
  return starts;
}

/** Whether the d at `index` stands right before what changes, as in dx, {d}x, d{x}, d\lambda, d(x) or d(x^{2}+1). */
function isBeforeChange(symbols, index, starts) {
  // The d in v_{d} or v_d is only a label.
  if (symbols[index - 1] === '_' || (symbols[index - 1] === '{' && symbols[index - 2] === '_')) {
    return false;
  }
  // The d in \frac3d x and x^d y is a whole part by itself.
  if (starts.has(index)) {
    return false;
  }
  let next = index + 1;
  if (symbols[index - 1] === '{' && symbols[next] === '}' && !starts.has(index - 1)) {
    next += 1;
  }
  while (symbols[next] === '{' || (symbols[next] === '}' && symbols[next - 1] === '{')) {
    next += 1;
  }
  const symbol = symbols[next] ?? '';
  if (/^[([]$/.test(symbol)) {
    return isChangeOf(symbols, next);
  }
  return isLetter(symbol);
}

/**
 * Whether a line has a derivative, or a small change such as the dx in y\,dy=2x\,dx.
 *
 * A d is often just a letter, for a distance or a difference: \frac{d}{4} is a quarter of it. But dx is read
 * as a small change everywhere, however it is spaced. d(x+1) and d^{2}x are products. Those are a derivative
 * only in a fraction with a d first or a small change above, and a small change below, as in \frac{d}{d(x+1)}.
 * If in doubt the answer is yes: a good hint that is refused does no harm, but a false one that passes does.
 *
 * This looks only for a d. The proof checker's own list has \partial, \int, \over and y', and the math reader
 * of the step checker can't read those, so a line with one is never judged.
 */
export function hasDerivative(latex) {
  const symbols = symbolsOf(withoutFunctionName(latex));
  const starts = argumentStarts(symbols);
  for (let i = 0; i < symbols.length; i++) {
    if (symbols[i] === 'd' && isBeforeChange(symbols, i, starts)) {
      return true;
    }
    let above = null;
    let below = null;
    if (/^\\[a-z]*frac$/.test(symbols[i])) {
      above = partFrom(symbols, i + 1);
      below = partFrom(symbols, i + 1 + above.length);
    } else if (/^(?:\/|\\div)$/.test(symbols[i])) {
      above = besideSlash(symbols, i, -1);
      below = besideSlash(symbols, i, 1);
    }
    if (above && hasChange(withoutBraces(below))) {
      const top = withoutBraces(above);
      const startsWithD = /^[-+([]*d/.test(top.join(''));
      if (startsWithD || hasChange(top)) {
        return true;
      }
    }
  }
  return false;
}
