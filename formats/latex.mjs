// Splits a line of LaTeX into its relations, without doing any math.
const relation = /^(?:=|<|>|\\leq?|\\geq?|\\neq?|\\approx)$/;

export const tokens = (latex) => [...latex.matchAll(/\\(?:begin|end)\{[^}]*\}|\\[a-zA-Z]+|\\.|./g)].map(([token]) => token);

/** Splits wherever `isSplit` matches outside braces and brackets. */
function split(latex, isSplit) {
  const pieces = [''];
  const splitters = [];
  let depth = 0;
  for (const token of tokens(latex)) {
    if (/^(?:[{([]|\\begin\{.*)$/.test(token)) depth += 1;
    if (/^(?:[})\]]|\\end\{.*)$/.test(token)) depth -= 1;
    if (depth === 0 && isSplit(token)) {
      splitters.push(token);
      pieces.push('');
    } else pieces[pieces.length - 1] += token;
  }
  return { pieces: pieces.map((piece) => piece.trim()), splitters };
}

/**
 * The relations in a line, and whether every one must be true or just one.
 * x=\pm2 becomes x=+2 or x=-2, because the engine misreads \pm.
 */
export function readLine(written) {
  const latex = written.trim();
  const system = latex.match(/^\\begin\{cases\}(.*)\\end\{cases\}$/);
  const parts = system
    ? split(system[1], (t) => t === '\\\\').pieces.filter(Boolean)
    : split(latex, (t) => t === '\\lor').pieces.flatMap((p) => (p.includes('\\pm') ? [p.replaceAll('\\pm', '+'), p.replaceAll('\\pm', '-')] : [p]));
  return {
    every: Boolean(system),
    relations: parts.map((part) => {
      const { pieces, splitters } = split(part, (t) => relation.test(t));
      return { sides: pieces, signs: splitters.map((s) => s.replace(/^(\\[lgn]e)q$/, '$1')) };
    }),
  };
}

const first = (latex) => readLine(latex).relations[0] ?? { sides: [latex], signs: [] };
/** A line with no relation, such as 2(x+3). */
export const isBare = (latex) => first(latex).signs.length === 0;
/** A line that carries on from the one before, such as =2x+6. */
export const isContinued = (latex) => first(latex).signs.length > 0 && first(latex).sides[0] === '';
/** A line that is true or false by itself. */
export const isStatement = (latex) => !isBare(latex) && !isContinued(latex);

/** A condition such as x\ne1, with nothing missing. */
export function isCondition(latex) {
  const { relations } = readLine(latex);
  return relations.length > 0 && relations.every(({ sides, signs }) => signs.length > 0 && sides.every(Boolean));
}

const name = /^(?:[a-zA-Z]|\\[a-z]+)(?:_(?:\w|\{\w+\}))?(?:\([a-z]\))?$/;
/**
 * The name on the left of y=2x+3 or f(x)=x+1, if the next line may carry on from it with =2x+5.
 *
 * Don't use this to ask whether a line somewhere on the page says what a letter is: that is `definitions`
 * below. In doubt, both keep the checker quiet. Here that means no name, and there it means a definition.
 */
export function definedName(latex) {
  const { relations } = readLine(latex);
  const { sides, signs } = first(latex);
  return relations.length === 1 && signs.length > 0 && signs.every((s) => s === '=') && name.test(sides[0]) ? sides[0] : null;
}

// ---- Which letters a page says something about. The step checker and validate.mjs must agree on this. ----

// One letter: a plain one, or a Greek one such as \theta or \Delta. Not a function such as \sin.
const oneLetter =
  /^(?:[a-zA-Z]|\\(?:[aA]lpha|[bB]eta|[gG]amma|[dD]elta|(?:var)?[eE]psilon|[zZ]eta|[eE]ta|(?:var)?[tT]heta|[iI]ota|(?:var)?[kK]appa|[lL]ambda|[mM]u|[nN]u|[xX]i|(?:var)?[pP]i|(?:var)?[rR]ho|(?:var)?[sS]igma|[tT]au|[uU]psilon|(?:var)?[pP]hi|[cC]hi|[pP]si|[oO]mega|ell|hbar))$/;
// Another look for the letter after it, as in \vec{v} or \mathrm{v}.
const look = /^\\(?:vec|hat|widehat|bar|overline|tilde|widetilde|dot|ddot|overrightarrow|boldsymbol|bm|math(?:rm|bf|it|sf|cal|bb))$/;
const blank = /^(?:\s|~|\\[,;:!> ]|\\left|\\right)$/;
const usualFunction = /^[fghyFGH]$/;

/** The pieces of some LaTeX, without spaces and without the \left and \right that only stretch a bracket. */
function piecesOf(latex) {
  return tokens(latex).filter((token) => !blank.test(token));
}

/** Where the group that starts here ends: after its last brace, or after one piece if it has none. */
function groupEnd(all, start) {
  // In v_\text{max}, the \text and its braces go together.
  let first = start;
  while (all[first] === '\\text' || look.test(all[first])) {
    first += 1;
  }
  let depth = 0;
  for (let at = first; at < all.length; at += 1) {
    if (all[at] === '{') {
      depth += 1;
    } else if (all[at] === '}') {
      depth -= 1;
    }
    if (depth <= 0) {
      return at + 1;
    }
  }
  return all.length;
}

/** The pieces of a group, without the braces around it. */
function insideGroup(all, start, end) {
  if (all[start] === '{') {
    return all.slice(start + 1, end - 1);
  }
  return all.slice(start, end);
}

/**
 * The letter that these pieces are a name for, or null. A name is a letter with, if you like, something small
 * after it and what a function is given: y, y_{1}, v_{\max}, y', \vec{v}, f(x), f^{\prime}(x) or f(x,y).
 * `isPlain` is true for a letter with nothing added. Nobody puts more than a few looks inside each other, so
 * after `mostInside` it gives up.
 */
function nameOf(all, mostInside = 5) {
  let letter = null;
  let at = 1;
  if (oneLetter.test(all[0])) {
    letter = all[0];
  } else if (mostInside > 0 && (look.test(all[0]) || all[0] === '{')) {
    // It may be \vec{v_{1}}, with the small number inside, or only {v}.
    let inside = 0;
    if (look.test(all[0])) {
      inside = 1;
    }
    at = groupEnd(all, inside);
    letter = nameOf(insideGroup(all, inside, at), mostInside - 1)?.letter ?? null;
  }
  if (letter === null) {
    return null;
  }
  const isPlain = all.length === 1;
  let hasPower = false;
  while (at < all.length && all[at] !== '(') {
    if (all[at] === "'") {
      at += 1;
    } else if (all[at] === '_') {
      at = groupEnd(all, at + 1);
    } else if (all[at] === '^') {
      const end = groupEnd(all, at + 1);
      const isSign = insideGroup(all, at + 1, end).every((piece) => /^(?:'|\*|\\prime|\\ast)$/.test(piece));
      if (!isSign) {
        hasPower = true;
      }
      at = end;
    } else {
      return null;
    }
  }
  if (at === all.length) {
    // x^{2}=5 is an equation to solve. It doesn't say what x is.
    if (hasPower) {
      return null;
    }
    return { letter, isPlain };
  }
  if (!isGiven(all.slice(at), letter)) {
    return null;
  }
  return { letter, isPlain: false };
}

/**
 * Whether the bracket after a letter can hold what a function is given: letters and numbers, as in f(x,y) or
 * y(0). a(b+c)=6 is an equation, but f(x+1) can hardly be a product.
 */
function isGiven(all, letter) {
  if (all.at(-1) !== ')') {
    return false;
  }
  const inside = all.slice(1, -1);
  if (inside.length === 0 || inside.includes('(') || inside.includes(')')) {
    return false;
  }
  // y(y-3)=10 is an equation to solve. A function isn't given itself.
  if (inside.includes(letter)) {
    return false;
  }
  if (usualFunction.test(letter)) {
    return true;
  }
  for (const part of inside.join(' ').split(',')) {
    const pieces = part.split(' ').filter(Boolean);
    const isNumber = /^-?[\d.]+$/.test(pieces.join(''));
    if (!isNumber && nameOf(pieces) === null) {
      return false;
    }
  }
  return true;
}

// How each relation is written for the step checker, which reads fewer of them.
const plainSign = new Map(
  Object.entries({
    '=': '=', ':=': '=', '\\coloneqq': '=', '\\approx': '\\approx', '\\simeq': '\\approx', '≈': '\\approx',
    '<': '<', '\\lt': '<', '>': '>', '\\gt': '>',
    '\\le': '\\le', '\\leq': '\\le', '\\leqslant': '\\le', '≤': '\\le', '\\ge': '\\ge', '\\geq': '\\ge', '\\geqslant': '\\ge', '≥': '\\ge',
    '\\nless': '\\ge', '\\ngtr': '\\le', '\\ne': '\\ne', '\\neq': '\\ne', '\\not=': '\\ne', '≠': '\\ne', '\\in': '\\in',
    '\\ll': '<', '\\gg': '>', '\\notin': '\\notin',
  }),
);
const words = /^\\(?:text|textrm|textit|textbf|mbox)$/;
const choice = /^\\(?:lor|vee)$/;
const between = /^(?:,|;|:|\\\\|\\(?:quad|qquad|land|wedge|Rightarrow|Longrightarrow|implies|iff|Leftrightarrow|therefore|because))$/;
const systemStart = /^\\begin\{(?:cases|aligned|align\*?|gathered|array)\}$/;
// A line with more facts than this is no longer a short remark. It also keeps a very long line quick to read.
const mostFacts = 20;
// The same for one side of a fact, in pieces.
const longestSide = 100;

/** What a line is made of, with := and \not= as one piece each. */
function piecesWithSigns(latex) {
  const all = [];
  for (const token of tokens(latex)) {
    if (token === '=' && (all.at(-1) === ':' || all.at(-1) === '\\not')) {
      all.push(all.pop() + token);
    } else {
      all.push(token);
    }
  }
  return all;
}

/** Where the bracket that opens here closes, or -1. */
function closingOf(all, start) {
  let depth = 0;
  for (let at = start; at < all.length; at += 1) {
    if (/^[([{]$/.test(all[at])) {
      depth += 1;
    } else if (/^[)\]}]$/.test(all[at])) {
      depth -= 1;
      if (depth === 0) {
        return at;
      }
    }
  }
  return -1;
}

/** A system without its \begin, \end and &, so that its rows read like any other line. */
function withoutSystem(all) {
  const start = all.findIndex((token) => !blank.test(token) && token !== '\\{');
  if (start < 0 || !systemStart.test(all[start])) {
    return all;
  }
  let from = start + 1;
  // The {l} in \begin{array}{l}.
  if (/array/.test(all[start]) && all[from] === '{') {
    from = closingOf(all, from) + 1;
  }
  return all.slice(from).filter((token) => token !== '&' && !token.startsWith('\\end{'));
}

/**
 * The separate facts in a line, as { sides, signs, isChoice }: x=5 and y>0 in \text{Let }x=5,\ y>0. A side is a
 * list of pieces. Words, commas and the rows of a system keep facts apart, and brackets around one don't count.
 * `isChoice` is true if only one fact on the line has to be true, as in x=2\lor x=3.
 */
function factsIn(latex) {
  const facts = [];
  let isChoice = false;
  // Names that share the relation after them, as in x,y>0.
  let waiting = [];
  let fact = { sides: [[]], signs: [] };

  const add = (sides, signs) => {
    if (facts.length < mostFacts) {
      facts.push({ sides, signs });
    }
  };
  const finish = () => {
    const { sides, signs } = fact;
    fact = { sides: [[]], signs: [] };
    if (signs.length > 0) {
      for (const name of waiting) {
        add([name, ...sides.slice(1)], signs);
      }
      waiting = [];
      add(sides, signs);
      return;
    }
    const only = sides[0].filter((token) => !blank.test(token));
    if (only.length === 0) {
      return;
    }
    // The 3 in x=2,3 is another value of x, and the 3 in x\ne2,3 is another number that x can't be.
    const before = facts.at(-1);
    const sign = before?.signs.join();
    if (sign === '=' && waiting.length === 0) {
      add([before.sides[0], sides[0]], ['=']);
      isChoice = true;
    } else if (sign === '\\ne' && nameOf(only) === null) {
      add([before.sides[0], sides[0]], ['\\ne']);
    }
    if (waiting.length < mostFacts && nameOf(only) !== null) {
      waiting.push(sides[0]);
    }
  };

  // In x>0\ y>0, only a space keeps the two apart. The y after it starts a new fact.
  const splitAtSpace = () => {
    const side = fact.sides.at(-1);
    if (side.length > longestSide || fact.sides[0].length > longestSide) {
      return;
    }
    const space = side.findLastIndex((token) => wideSpace.test(token));
    if (fact.signs.length === 0 || space < 0 || lettersUsed([fact.sides[0].join('')]).used.size === 0) {
      return;
    }
    const [before, after] = [side.slice(0, space), side.slice(space + 1)].map((part) => part.filter((token) => !blank.test(token)));
    if (/^-?[\d.]+$/.test(before.join('')) && after.length > 0 && nameOf(after) !== null) {
      side.splice(space);
      finish();
      fact.sides[0].push(...after);
    }
  };

  const readPieces = (all, mostInside) => {
    let depth = 0;
    let at = 0;
    while (at < all.length) {
      const token = all[at];
      // x>1,000 is one number, and so is x>2,5 for people who write a comma for a point.
      const digits = digitsAfterComma(all, at);
      if (depth === 0 && digits !== null && isOrder(fact.signs.at(-1)) && /\d/.test(all[at - 1])) {
        if (digits.length !== 3) {
          fact.sides.at(-1).push('.');
        }
        fact.sides.at(-1).push(...digits);
        at += digits.length + 1;
        continue;
      }
      if (depth === 0 && words.test(token) && all[at - 1] !== '_' && all[at - 1] !== '^') {
        const end = groupEnd(all, at + 1);
        if (/^\W*or\W*$/.test(all.slice(at + 1, end).join('').replace(/[{}]/g, ''))) {
          isChoice = true;
        }
        finish();
        at = end;
        continue;
      }
      // x=2\ (x>0) has a remark in brackets. In P(X=2)=0.3, the brackets hold what P is given.
      if (depth === 0 && /^[([]$/.test(token) && mostInside > 0 && !belongsToLetter(all, at)) {
        const end = closingOf(all, at);
        const inside = all.slice(at + 1, Math.max(end, at + 1));
        if (inside.at(-1) === '\\right') {
          inside.pop();
        }
        if (inside.some((piece) => plainSign.has(piece))) {
          if (all[at - 1] === '\\left') {
            fact.sides.at(-1).pop();
          }
          finish();
          readPieces(inside, mostInside - 1);
          finish();
          at = end + 1;
          continue;
        }
      }
      if (/^(?:[{([]|\\begin\{.*)$/.test(token)) {
        depth += 1;
      } else if (/^(?:[})\]]|\\end\{.*)$/.test(token)) {
        depth -= 1;
      }
      if (depth === 0 && plainSign.has(token)) {
        splitAtSpace();
        fact.signs.push(plainSign.get(token));
        fact.sides.push([]);
        // The comma in \notin\{1,2\} belongs to the set.
        if (/^\\(?:not)?in$/.test(token)) {
          const next = all.slice(at + 1, at + 1 + longestSide);
          const end = next.indexOf('\\}');
          if (end > 0 && next.find((piece) => !blank.test(piece)) === '\\{') {
            fact.sides.at(-1).push(...next.slice(0, end + 1));
            at += end + 2;
            continue;
          }
        }
      } else if (depth === 0 && (between.test(token) || choice.test(token))) {
        if (choice.test(token)) {
          isChoice = true;
        }
        finish();
      } else {
        fact.sides.at(-1).push(token);
      }
      at += 1;
    }
  };
  readPieces(withoutSystem(piecesWithSigns(latex)), 3);
  finish();
  // People write x\ne2 or x\ne3 when they mean both.
  if (facts.every(({ signs }) => signs.join() === '\\ne')) {
    isChoice = false;
  }
  return facts.map((one) => ({ ...one, isChoice }));
}

// A space that somebody wrote on purpose.
const wideSpace = /^(?:~|\\[,;: ])$/;
const isOrder = (sign) => /^(?:<|>|\\le|\\ge)$/.test(sign);

/** The digits right after a comma, if nothing else belongs to them, as in x>1,000. Null for x>0,5<y. */
function digitsAfterComma(all, at) {
  if (all[at] !== ',') {
    return null;
  }
  let end = at + 1;
  while (/^\d$/.test(all[end])) {
    end += 1;
  }
  let next = end;
  while (next < all.length && blank.test(all[next])) {
    next += 1;
  }
  const isAlone = next >= all.length || between.test(all[next]) || choice.test(all[next]) || words.test(all[next]) || all[next] === ')';
  if (end === at + 1 || !isAlone) {
    return null;
  }
  return all.slice(at + 1, end);
}

/**
 * The same condition without a set, which the step checker can't read: 0<x\le5 for x\in(0,5], and x\ne1 for
 * x\notin\{1\}. An empty list if the set rules nothing out, and null if this can't be done.
 */
function withoutSet(sides, sign) {
  const [name, set] = sides.map((side) => side.filter((piece) => !blank.test(piece)).join(''));
  if (sign === '\\notin') {
    const inside = /^\\\{(.*)\\\}$/.exec(set)?.[1];
    if (inside === undefined || /[{}()[\]]/.test(inside)) {
      return null;
    }
    return inside.split(',').map((value) => `${name}\\ne ${value}`);
  }
  const interval = /^([([])([^()[\],]+),([^()[\],]+)([)\]])$/.exec(set);
  if (interval === null) {
    return null;
  }
  const [, open, low, high, close] = interval;
  let written = name;
  if (!low.includes('\\infty')) {
    written = `${low}${{ '(': '<', '[': '\\le ' }[open]}${written}`;
  }
  if (!high.includes('\\infty')) {
    written += `${{ ')': '<', ']': '\\le ' }[close]}${high}`;
  }
  if (written === name) {
    return [];
  }
  return [written];
}

/** Whether the bracket that opens here belongs to what is before it, as in P(X=2) or P_{1}\left(X=2\right). */
function belongsToLetter(all, open) {
  let before = all[open - 1];
  if (before === '\\left') {
    before = all[open - 2];
  }
  return before !== undefined && (oneLetter.test(before) || /^[}'\d]$/.test(before));
}

const isPlusMinus = (piece) => piece === '\\pm' || piece === '\\mp';

/** The same text with one sign for every \pm, and the other for every \mp. */
function withSigns(text, plus, minus) {
  return text.replace(/\\pm(?![a-zA-Z])/g, plus).replace(/\\mp(?![a-zA-Z])/g, minus);
}

/**
 * The values that a line gives, each as { name, letter, isPlain, latex }. For f(x)=2x that is f(x) and f. Only the
 * letter counts, so y_{1}=5 also says something about y. It doesn't matter how the line is written: 5=a,
 * b=3,\ a=5, a=\pm2 and a\approx5 all say what a is. `latex` is one value with an equals sign, such as a=+2, and
 * `value` is only the +2.
 */
export function definitions(latex) {
  const found = [];
  for (const { sides, signs } of factsIn(latex)) {
    if (signs.some((sign) => sign !== '=' && sign !== '\\approx') || sides.length > mostFacts) {
      continue;
    }
    const pieces = sides.map((side) => side.filter((piece) => !blank.test(piece)));
    // =5 carries on from the line above.
    if (pieces[0].length === 0) {
      continue;
    }
    for (const [i, side] of pieces.entries()) {
      if (side.length === 0) {
        continue;
      }
      const named = nameOf(side);
      if (named === null) {
        continue;
      }
      // x+2=x is an equation to solve. It doesn't say what x is.
      if (i > 0 && pieces.some((other, j) => j !== i && other.includes(named.letter))) {
        continue;
      }
      const name = sides[i].join('').trim();
      const written = sides.map((other) => other.join('')).join('=');
      const others = sides.filter((_, j) => j !== i);
      const value = others.at(-1)?.join('').trim() ?? '';
      if (!pieces.some((other) => other.some(isPlusMinus))) {
        found.push({ name, ...named, latex: written, value });
        continue;
      }
      for (const [plus, minus] of [['+', '-'], ['-', '+']]) {
        found.push({ name, ...named, latex: withSigns(written, plus, minus), value: withSigns(value, plus, minus) });
      }
    }
  }
  return found;
}

/**
 * The conditions in a line, each as { letters, latex, isChoice, isKind }: x>0, 0<x<5, x\ne0 or x\in[0,1]. `letters` are
 * the ones it says something about, each { letter, isPlain }. f(x)>0 is about f, not about x. `latex` is the
 * condition alone, without words around it. `isKind` is true for n\in\mathbb{Z}, which only says what kind of number
 * n is.
 */
export function conditions(latex) {
  const found = [];
  for (const { sides, signs, isChoice } of factsIn(latex)) {
    if (signs.every((sign) => sign === '=' || sign === '\\approx') || sides.length > mostFacts) {
      continue;
    }
    // Every letter is a real number already, so this rules nothing out.
    if (signs.join() === '\\in' && /^\s*(?:\\mathbb\{R\}|\\mathbb R|\\R)\s*$/.test(sides[1].join(''))) {
      continue;
    }
    const letters = [];
    for (const side of sides) {
      const pieces = side.filter((piece) => !blank.test(piece));
      if (pieces.length === 0) {
        continue;
      }
      const named = nameOf(pieces);
      if (named !== null) {
        letters.push({ letter: named.letter, isPlain: named.isPlain });
        continue;
      }
      for (const letter of lettersUsed([side.join('')]).used) {
        letters.push({ letter, isPlain: false });
      }
    }
    if (signs.length === 1 && /^\\(?:not)?in$/.test(signs[0])) {
      const plain = withoutSet(sides, signs[0]);
      if (plain !== null) {
        found.push(...plain.map((one) => ({ letters, latex: one, isChoice, isKind: false })));
        continue;
      }
    }
    const isKind = signs.join() === '\\in' && /^\s*\\mathbb\s*(?:\{\s*[NZQ]\s*\}|[NZQ])\s*$/.test(sides[1].join(''));
    let written = sides[0].join('');
    for (const [i, sign] of signs.entries()) {
      const next = sides[i + 1].join('');
      written += sign;
      // \le x, not \lex.
      if (/[a-zA-Z]$/.test(sign) && /^[a-zA-Z]/.test(next)) {
        written += ' ';
      }
      written += next;
    }
    // x\ne\pm2 rules out both.
    if (signs.join() === '\\ne' && sides.flat().some(isPlusMinus)) {
      for (const [plus, minus] of [['+', '-'], ['-', '+']]) {
        found.push({ letters, latex: withSigns(written, plus, minus).trim(), isChoice, isKind });
      }
      continue;
    }
    found.push({ letters, latex: written.trim(), isChoice, isKind });
  }
  return found;
}

/** The pieces of some LaTeX without spaces, except for those between words. */
function piecesAndWords(latex) {
  const raw = tokens(latex);
  const all = [];
  let wordsEnd = 0;
  for (const [at, token] of raw.entries()) {
    if (at >= wordsEnd && words.test(token)) {
      wordsEnd = groupEnd(raw, at + 1);
    }
    if (at < wordsEnd || !blank.test(token)) {
      all.push(token);
    }
  }
  return all;
}

// In t\text{ is positive} the words are about t. In \text{Find }t\text{.} they aren't.
const saysMore = /^\W*(?:is|are|be|in|must|can|cannot|has|means|represents|measures|denotes|stands)\b/;

/**
 * What the words in a line are about: { words, letters, hasNoLetter }. `letters` are the ones that words follow, as in
 * t\text{ is positive}. `hasNoLetter` is true for \text{length}>0, where words stand in for the letter.
 */
export function remarks(latex) {
  const all = piecesAndWords(latex);
  const said = [];
  const letters = new Set();
  let hasNoLetter = false;
  let at = 0;
  while (at < all.length) {
    if (!words.test(all[at])) {
      at += 1;
      continue;
    }
    const end = groupEnd(all, at + 1);
    const written = insideGroup(all, at + 1, end).join('');
    said.push(written.replace(/\s/g, ''));
    // With the spaces, because x\text{ increases} doesn't say what x is in.
    if (saysMore.test(written) && oneLetter.test(all[at - 1]) && (at === 1 || words.test(all[at - 2]) || all[at - 2] === '}')) {
      letters.add(all[at - 1]);
    }
    const sign = plainSign.get(all[end]);
    if (sign !== undefined && sign !== '=' && sign !== '\\approx') {
      hasNoLetter = true;
    }
    at = end;
  }
  return { words: said.join(' '), letters, hasNoLetter };
}

/** The numbers in a list, a point or a set, such as -1 and 3 in \left(-1,3\right). Empty if anything else is there. */
export function numbersIn(latex) {
  const plain = piecesOf(latex).join('').replace(/^(?:\\therefore|\\Rightarrow)/, '');
  const inside = plain.replace(/^(?:\(|\[|\\\{)(.*)(?:\)|\]|\\\})$/, '$1');
  const parts = inside.split(',');
  if (parts.length > mostFacts || !parts.every((part) => /^-?(?:\d+(?:\.\d+)?|\\frac\{\d+\}\{\d+\})$/.test(part))) {
    return [];
  }
  return parts;
}

/** What has to be positive or zero for the roots and logarithms in a line to exist: t for y=\sqrt{t} or x=\ln(t). */
export function insideRootsAndLogs(latex) {
  const all = piecesOf(latex);
  const found = [];
  for (const [at, piece] of all.entries()) {
    const isRoot = piece === '\\sqrt' && all[at + 1] === '{';
    const isLog = /^\\(?:ln|log)$/.test(piece) && all[at + 1] === '(';
    if ((isRoot || isLog) && found.length < mostFacts) {
      const end = closingOf(all, at + 1);
      // A line that never closes can't be read anyway, and looking on from every root in it would take long.
      if (end < 0) {
        break;
      }
      found.push(all.slice(at + 2, end).join(''));
    }
  }
  return found;
}

/**
 * The letters that some lines use, as { used, labels }. Words in \text don't count. The f in x_{f} is a label:
 * it says which x this is.
 */
export function lettersUsed(latexes) {
  const used = new Set();
  const labels = new Set();
  for (const latex of latexes) {
    const all = piecesOf(latex);
    let at = 0;
    // Everything before this place is part of a label.
    let labelEnd = 0;
    while (at < all.length) {
      if (all[at] === '\\text') {
        at = groupEnd(all, at);
        continue;
      }
      if (all[at] === '_' && at >= labelEnd && oneLetter.test(all[at - 1])) {
        // Only below a letter: the a in \int_{a} or \log_a is really used, and so is the n in x_{n+1}.
        const end = groupEnd(all, at + 1);
        if (all.slice(at + 1, end).every((piece) => /^(?:[a-zA-Z\d{},.]|\\[a-zA-Z]+)$/.test(piece))) {
          labelEnd = end;
        }
      } else if (oneLetter.test(all[at])) {
        if (at < labelEnd) {
          labels.add(all[at]);
        } else {
          used.add(all[at]);
        }
      }
      at += 1;
    }
  }
  return { used, labels };
}

/**
 * Whether a definition matters to a step that uses these letters. After n=3, the n in a_{n} may be a number, so
 * it does. But f(x)=x or f_{1}=5 has nothing to do with the f in x_{f}, because neither says what f alone is.
 */
export function mattersTo({ letter, isPlain }, { used, labels }) {
  return used.has(letter) || (isPlain && labels.has(letter));
}
