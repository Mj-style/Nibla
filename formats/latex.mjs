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
