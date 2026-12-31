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
 * Don't use this to ask whether a line somewhere on the page says what a letter is: that is `definition`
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

/**
 * What a line such as a=5 or f(x)=2x gives a meaning to, or null: { name, letter, isPlain }. For f(x)=2x that is
 * f(x) and f. Only the letter counts, so y_{1}=5 also says something about y.
 */
export function definition(latex) {
  const { relations } = readLine(latex);
  if (relations.length !== 1) {
    return null;
  }
  const { sides, signs } = relations[0];
  if (signs.length === 0 || signs.some((sign) => sign !== '=')) {
    return null;
  }
  let pieces = piecesOf(sides[0]);
  // The a in \text{Let }a=5.
  while (pieces[0] === '\\text') {
    pieces = pieces.slice(groupEnd(pieces, 0));
  }
  const found = nameOf(pieces);
  if (found === null) {
    return null;
  }
  return { name: sides[0], ...found };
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

// ---- Conditions and values, however a page writes them ----

const comparison = /^(?:<|>|\\(?:le|ge|ne|in|notin))$/;
const compares = /[<>]|\\(?:[lg]t|[lg]eq?|[lg]eqslant|neq?|gg|ll|not|in|notin)(?![a-zA-Z])/;
// Other ways to write the same sign.
const usualSign = new Map([
  ['\\lt', '<'], ['\\gt', '>'], ['\\ll', '<'], ['\\gg', '>'], ['\\leq', '\\le'], ['\\geq', '\\ge'], ['\\leqslant', '\\le'], ['\\geqslant', '\\ge'], ['\\neq', '\\ne'],
]);
const between = /^(?:[,;]|\\\\|\\q?quad|\\land|\\wedge|\\Rightarrow|\\implies|\\iff|\\Leftrightarrow|\\therefore|\\because)$/;
// Words that add nothing to what is said.
const plainWord = /^(?:let|for|if|when|where|with|as|since|assume|assuming|suppose|given|case|say|so|then|hence|thus|domain|condition|and|or|\d*)$/;

/**
 * What a line says, piece by piece: { parts, isUnclear }. 'y=3,\ x>0' has two parts. `isUnclear` is true when
 * the line also has words that may matter, such as "is an integer".
 */
function partsOf(latex) {
  let written = latex.trim().replace(/[.:]$/, '');
  const system = written.match(/^\\begin\{cases\}(.*)\\end\{cases\}$/);
  if (system) {
    written = system[1];
  }
  const all = tokens(written);
  const parts = [''];
  let isUnclear = false;
  let depth = 0;
  let at = 0;
  while (at < all.length) {
    const token = all[at];
    const isLabel = all[at - 1] === '_' || all[at - 1] === '^';
    if (token === '\\text' && depth === 0 && !isLabel) {
      const end = groupEnd(all, at);
      const words = all.slice(at + 1, end).join('').toLowerCase().split(/[^a-z\d]+/);
      if (!words.every((word) => plainWord.test(word))) {
        isUnclear = true;
      }
      if (words.includes('or') && parts.at(-1).trim() !== '') {
        parts[parts.length - 1] += '\\lor ';
      } else {
        parts.push('');
      }
      at = end;
      continue;
    }
    if (/^(?:[{([]|\\\{)$/.test(token)) {
      depth += 1;
    } else if (/^(?:[})\]]|\\\})$/.test(token)) {
      depth -= 1;
    }
    if (depth === 0 && between.test(token)) {
      parts.push('');
    } else if (token === '\\not' && all[at + 1] === '=') {
      parts[parts.length - 1] += '\\ne ';
      at += 1;
    } else if (usualSign.has(token)) {
      parts[parts.length - 1] += `${usualSign.get(token)} `;
    } else if (token !== '&') {
      parts[parts.length - 1] += token;
    }
    at += 1;
  }
  const found = [];
  for (const part of parts) {
    // The brackets in (x>0) say nothing.
    const inside = part.trim().match(/^(?:\\left)?\(([^()]*)\)$/);
    if (inside && compares.test(inside[1].replace(/\\right$/, ''))) {
      found.push(inside[1].replace(/\\right$/, '').trim());
    } else if (inside && inside[1].includes('=')) {
      found.push(inside[1].replace(/\\right$/, '').trim());
    } else if (part.trim() !== '') {
      found.push(part.trim());
    }
  }
  return { parts: found, isUnclear };
}

/** The two sides of x\in A or 0<x, or more, and the signs between them. */
const compared = (part) => split(part, (token) => comparison.test(token));
const isNumber = (latex) => latex.trim() !== '' && lettersUsed([latex.replaceAll('\\pi', '')]).used.size === 0;

/**
 * The values that a line gives, as a list of { name, letter, isPlain, latex }. Besides a line that is a
 * `definition`, that is every definition in a list such as b=3,\ a=5, and a letter and a number on either side
 * of an equals sign: 5=a, a=\pm2, a=2\lor a=3, a\approx5, or a row of a system.
 */
export function definitions(latex) {
  const found = [];
  const whole = definition(latex);
  if (whole !== null) {
    found.push({ ...whole, latex });
  }
  const addOnce = (value) => {
    if (!found.some(({ name }) => name === value.name)) {
      found.push(value);
    }
  };
  const isSystem = /^\s*\\begin\{cases\}/.test(latex);
  const { parts } = partsOf(latex);
  for (const written of parts) {
    const part = written.replace(/\\approx(?![a-zA-Z])/g, '=');
    const single = definition(part);
    // A row such as y=2x+1 belongs to a system to solve. It doesn't say what y is.
    if (single !== null && (!isSystem || isNumber(part.slice(part.indexOf('=') + 1)))) {
      addOnce({ ...single, latex: part });
    }
    for (const { sides, signs } of readLine(part).relations) {
      if (signs.length === 0 || signs.some((sign) => sign !== '=') || !sides.some(isNumber)) {
        continue;
      }
      for (const side of sides) {
        const name = nameOf(piecesOf(side));
        if (name !== null) {
          addOnce({ name: side, ...name, latex: part });
        }
      }
    }
  }
  return found;
}

/**
 * The conditions in a line, or null if it has none: { parts, isUnclear }. Each part is { latex, letters, isWhole }:
 * `latex` uses only the signs the step checker reads, or is null if the part can't be written that way.
 * `letters` is what `mattersTo` needs. With `isWhole`, `latex` is a letter that stands for a whole number.
 * `isUnclear` is true when words or a set in the line may rule out more numbers.
 */
export function conditions(latex) {
  if (!compares.test(latex)) {
    return null;
  }
  const line = partsOf(latex);
  const found = [];
  let isUnclear = line.isUnclear;
  // The x in x,y>0, until its sign comes.
  let waiting = [];
  let last = null;
  const add = (part, about = part) => found.push({ latex: part, letters: lettersUsed([about]), isWhole: false });
  for (const part of line.parts) {
    const { pieces, splitters } = compared(part);
    if (splitters.length === 0) {
      if (last?.splitters.at(-1) === '\\ne' && isNumber(part)) {
        add(`${last.pieces[0]}\\ne ${part}`);
      } else if (nameOf(piecesOf(part)) !== null) {
        waiting.push(part);
      } else if (!part.includes('=')) {
        isUnclear = true;
      }
      continue;
    }
    last = { pieces, splitters };
    if (pieces.includes('') || part.startsWith('\\{')) {
      add(null, part);
      continue;
    }
    const givenTo = pieces.map((piece) => piecesOf(piece)).filter((piece) => piece.includes('(') && nameOf(piece) !== null);
    if (givenTo.length > 0) {
      // f(x)>0 is about f, and says nothing about x.
      add(null, nameOf(givenTo[0]).letter);
      continue;
    }
    const subjects = [pieces[0]];
    if (nameOf(piecesOf(pieces[0])) !== null) {
      subjects.push(...waiting);
    }
    waiting = [];
    for (const subject of subjects) {
      if (splitters.includes('\\in') || splitters.includes('\\notin')) {
        addSet(subject, splitters[0], pieces.slice(1).join(' '), add, found);
      } else if (splitters[0] === '\\ne' && splitters.length === 1) {
        addExcluded(subject, pieces[1], add);
      } else {
        add(subject + part.slice(pieces[0].length));
      }
    }
  }
  if (waiting.length > 0) {
    isUnclear = true;
  }
  if (found.length === 0) {
    return null;
  }
  return { parts: found, isUnclear };
}

/** x\ne\pm2 and x\ne2\lor-2 rule out both numbers, although the signs say that one is enough. */
function addExcluded(subject, numbers, add) {
  for (const choice of split(numbers, (token) => token === '\\lor').pieces) {
    if (/\\(?:pm|mp)(?![a-zA-Z])/.test(choice)) {
      add(`${subject}\\ne ${choice.replace(/\\(?:pm|mp)(?![a-zA-Z])/g, '+')}`);
      add(`${subject}\\ne ${choice.replace(/\\(?:pm|mp)(?![a-zA-Z])/g, '-')}`);
    } else {
      add(`${subject}\\ne ${choice}`);
    }
  }
}

/** Writes x\in(0,5] as 0<x\le5. A union gives a choice, and \mathbb{R} says nothing. */
function addSet(subject, sign, written, add, found) {
  const set = piecesOf(written).join('');
  const without = set.match(/^(?:\\mathbb\{?R\}?(?:\\setminus|\\backslash))?\\\{([^{}]*)\\\}$/);
  if (without && (sign === '\\notin' || set.startsWith('\\mathbb'))) {
    for (const number of without[1].split(',')) {
      addExcluded(subject, number, add);
    }
    return;
  }
  if (sign === '\\in') {
    if (/^\\mathbb\{?[RC]\}?$/.test(set)) {
      return;
    }
    const whole = set.match(/^\\mathbb\{?[ZN]\}?(\^\{?\+\}?|_\{>0\})?$/);
    if (whole) {
      found.push({ latex: subject, letters: lettersUsed([subject]), isWhole: true });
      if (whole[1]) {
        add(`${subject}>0`);
      } else if (set.includes('N')) {
        add(`${subject}\\ge0`);
      }
      return;
    }
    const ranges = [];
    for (const range of set.split('\\cup')) {
      const ends = range.match(/^([[(])([^,]+),([^,]+)([\])])$/);
      if (!ends) {
        break;
      }
      const [, open, from, to, close] = ends;
      let text = subject;
      if (from !== '-\\infty') {
        const least = { '(': '<', '[': '\\le ' }[open];
        text = `${from}${least}${text}`;
      }
      if (!/^\+?\\infty$/.test(to)) {
        const most = { ')': '<', ']': '\\le ' }[close];
        text = `${text}${most}${to}`;
      }
      ranges.push(text);
    }
    if (ranges.length === set.split('\\cup').length) {
      if (!ranges.includes(subject)) {
        add(ranges.join('\\lor '));
      }
      return;
    }
  }
  add(null, subject);
}
