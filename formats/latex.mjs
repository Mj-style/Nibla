// Splits a line of LaTeX into its relations, without doing any math.
const relation = /^(?:=|<|>|\\leq?|\\geq?|\\neq?|\\approx)$/;

export const tokens = (latex) => [...latex.matchAll(/\\(?:begin|end)\{[^}]*\}|\\[a-zA-Z]+|\\.|./g)].map(([token]) => token);

/** Splits wherever `isSplit` matches outside braces and brackets. `clean` takes the spaces off each piece. */
function split(latex, isSplit, clean = (piece) => piece.trim()) {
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
  return { pieces: pieces.map(clean), splitters };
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

// ---- Conditions, however a page writes them ----

const comparison = /^(?:<|>|\\(?:le|ge|ne|in|notin))$/;
const compares = /[<>]|\\(?:[lg]t|[lg]eq?|[lg]eqslant|neq?|gg|ll|not|in|notin)(?![a-zA-Z])/;
// Other ways to write the same sign.
const usualSign = new Map([
  ['\\lt', '<'], ['\\gt', '>'], ['\\ll', '<'], ['\\gg', '>'], ['\\leq', '\\le'], ['\\geq', '\\ge'], ['\\leqslant', '\\le'], ['\\geqslant', '\\ge'], ['\\neq', '\\ne'],
]);
// What comes after one of these was worked out from what stands before it.
const leadsTo = /^(?:\\Rightarrow|\\implies|\\iff|\\Leftrightarrow|\\therefore)$/;
const leadsToWord = /^(?:so|then|hence|thus|therefore)$/;
const between = /^(?:[,;]|\\\\|\\q?quad|\\land|\\wedge|\\Rightarrow|\\implies|\\iff|\\Leftrightarrow|\\therefore|\\because)$/;
// Words that rule out no numbers, wherever they stand.
const plainWord =
  /^(?:let|for|if|when|where|with|as|since|assume|assuming|suppose|given|case|say|so|then|hence|thus|therefore|domain|condition|and|or|is|are|be|the|an|solve|graph|sketch|find|check|question|problem|exercise|example|part|answer|solution|[a-z]|\d*)$/;
// Words in front of a condition are a label or a task, such as "Estimate", unless they have one of these.
const limitingWord = /^(?:integers?|whole|natural|even|odd|primes?|rational|irrational|positive|negative|non\w*|multiples?|divisible|digits?|only|except|excluding|not|but|without|distinct|different|unless)$/;
// a), (b), 2. or (iii) in front of a line.
const label = /^(?:\s|~|\\[,;: ])*(?:(?:[a-zA-Z]|\d+|[ivx]+)\)|(?:\d+\.|\((?:[a-zA-Z]|\d+|[ivx]+)\))(?=\s|~|\\[,;: ]))/;
// Reading a line takes time that grows faster than its length. A longer line counts as it did before we read these.
const mostToRead = 500;
// No letter with its label is longer than this.
const mostInName = 40;

/**
 * Leaves out spaces at both ends, and keeps the last space of "x\ ", which belongs to its backslash. Only
 * conditions are read this way. A value such as x\ =5 isn't read as one.
 */
const trimmed = (latex) => latex.trimStart().replace(/(?<!\\)\s+$/, '');

/** The same with each sign written the usual way, and without the & that only lines things up. */
function withUsualSigns(latex) {
  let text = '';
  for (const token of tokens(latex.replace(/\\not\s*=/g, '\\ne '))) {
    if (usualSign.has(token)) {
      text += `${usualSign.get(token)} `;
    } else if (token !== '&') {
      text += token;
    }
  }
  return text;
}

const space = /^(?:\s|~|\\[,;:!> ])$/;
const wideSpace = /^(?:~|\\[;:> ])$/;
const operator = /^(?:[-+*/^_]|\\(?:cdot|times|div|pm|mp|lor|vee))$/;
const isSign = (token) => token === '=' || token === '\\approx' || token === '\\not' || comparison.test(token) || usualSign.has(token);

/** The next place where a statement goes on or ends: a sign, a comma or words, outside brackets. */
function nextStop(all, from) {
  let depth = 0;
  for (let at = from; at < all.length; at += 1) {
    if (depth === 0 && (isSign(all[at]) || between.test(all[at]) || all[at] === '\\text')) {
      return at;
    }
    if (/^[{([]$/.test(all[at])) {
      depth += 1;
    } else if (/^[})\]]$/.test(all[at])) {
      depth -= 1;
    }
  }
  return all.length;
}

/**
 * Whether the space at this place ends one statement and starts another, as in 0<x\ x<5. Then nothing else stands
 * between them, and without this it would read as 0<x*x<5. A narrow space may stand inside a product, so there
 * it must be clear that this isn't one. `open` is the statement so far, and `stop` the next place that ends a side.
 */
function isBetweenStatements(open, all, at, stop) {
  if (open.sign === null || open.side.trim() === '' || !open.hasLetter || operator.test(open.previous)) {
    return false;
  }
  let start = at;
  while (start < stop && blank.test(all[start])) {
    start += 1;
  }
  if (start === stop || stop === all.length || !isSign(all[stop]) || (all[start] !== '-' && operator.test(all[start]))) {
    return false;
  }
  const last = trimmed(open.side);
  // 10\ 000 is one number.
  if (/\d$/.test(last) && /^\d{3}(?!\d)/.test(all.slice(start, start + 4).join(''))) {
    return false;
  }
  if (all.slice(at, start).some((token) => wideSpace.test(token))) {
    return true;
  }
  // Nobody writes x*x or 0*x, and nobody writes a<b>c or a\ne b\ne c.
  const sign = usualSign.get(all[stop]) ?? all[stop];
  const goesOn = [/^(?:<|\\le)$/, /^(?:>|\\ge)$/, /^(?:=|\\approx)$/].some((way) => way.test(open.sign) && way.test(sign));
  const isSameName = last.length < mostInName && nameOf(piecesOf(last)) !== null && last === all.slice(start, stop).join('').trim();
  return !goesOn || last === '0' || isSameName;
}

/** Whether the comma at this place only makes a big number easier to read, as in 1,000. x\ne1,200 is a list. */
function isInsideNumber(before, all, at) {
  return (
    all[at] === ',' &&
    /(?:^|[^\d.])\d{1,3}(?:\d{3})*$/.test(before) &&
    /^\d{3}(?!\d)/.test(all.slice(at + 1, at + 5).join('')) &&
    !/\\(?:ne|notin)(?![a-zA-Z])/.test(before)
  );
}

/**
 * What a line says, piece by piece. 'y=3,\ x>0' has two parts, each { latex, limit, isResult }. `limit` is true
 * for words that may rule numbers out, such as "is an integer". Such a part has no LaTeX. `isResult` is true for
 * what comes after an arrow or a word such as "so".
 */
function partsOf(written) {
  const latex = written.trim().replace(label, '').replace(/[.:]$/, '');
  const parts = [];
  // A system with nothing but words before it. Its rows are like a list.
  let isSystem = false;
  let isResult = false;
  if (latex.length > mostToRead) {
    return parts;
  }
  const all = tokens(latex);
  let text = '';
  // What `isBetweenStatements` needs to know of the part so far. `side` is what comes after its last sign.
  let open;
  const startPart = () => {
    text = '';
    open = { sign: null, side: '', hasLetter: false, previous: '' };
  };
  const addToken = (token) => {
    if (depth === 0 && isSign(token)) {
      open.sign = usualSign.get(token) ?? token;
      open.side = '';
    } else {
      open.side += token;
    }
    if (!blank.test(token)) {
      open.previous = token;
    }
    open.hasLetter ||= oneLetter.test(token);
    text += withUsualSigns(token);
  };
  const endPart = () => {
    const part = withoutSpace(text);
    if (part !== '') {
      parts.push({ latex: part, limit: false, isResult });
    }
    startPart();
  };
  let depth = 0;
  let at = 0;
  let stop = -1;
  startPart();
  while (at < all.length) {
    const token = all[at];
    const isEmpty = open.previous === '';
    if (stop < at && depth === 0) {
      stop = nextStop(all, at);
    }
    const isLabel = all[at - 1] === '_' || all[at - 1] === '^';
    if (token === '\\begin{cases}' && isEmpty) {
      isSystem = true;
    } else if (token === '\\end{cases}' && isSystem) {
      endPart();
    } else if (token === '\\text' && depth === 0 && !isLabel) {
      const end = groupEnd(all, at);
      const words = all.slice(at + 1, end).join('').toLowerCase().split(/[^a-z\d]+/);
      if (words.includes('or') && !isEmpty) {
        addToken('\\lor');
        text += ' ';
      } else {
        endPart();
      }
      isResult ||= words.some((word) => leadsToWord.test(word));
      let isLimit = !words.every((word) => plainWord.test(word));
      if (parts.length === 0 && isEmpty) {
        isLimit = words.some((word) => limitingWord.test(word));
      }
      if (isLimit) {
        parts.push({ latex: null, limit: true, isResult });
      }
      at = end;
      continue;
    } else if (depth === 0 && token === '(' && (isEmpty || space.test(all[at - 1])) && statesSomething.test(insideBrackets(all, at))) {
      // The brackets in (x>0) say nothing, and what they hold stands on its own. In P(x>0) they belong to the P.
      if (isEmpty) {
        startPart();
      }
      endPart();
      const inside = insideBrackets(all, at);
      parts.push(...partsOf(inside).map((part) => ({ ...part, isResult: isResult || part.isResult })));
      at += tokens(inside).length + 1;
    } else if (token === ':' && /^\s*\d+\s*$/.test(text)) {
      // The number in \text{Case }2: only counts the cases.
      startPart();
    } else if (depth === 0 && isInsideNumber(text, all, at)) {
      at += 1;
      continue;
    } else if (depth === 0 && between.test(token)) {
      endPart();
      isResult ||= leadsTo.test(token);
    } else if (depth === 0 && space.test(token) && isBetweenStatements(open, all, at, stop)) {
      endPart();
    } else if (token === '\\not' && all[at + 1] === '=') {
      addToken('\\ne');
      text += ' ';
      at += 1;
    } else {
      if (/^(?:[{([]|\\\{)$/.test(token)) {
        depth += 1;
      } else if (/^(?:[})\]]|\\\})$/.test(token)) {
        depth -= 1;
      }
      addToken(token);
    }
    at += 1;
  }
  endPart();
  return parts;
}

const statesSomething = new RegExp(`=|${compares.source}`);

/** What stands between the bracket at this place and the one that closes it, or nothing if none does. */
function insideBrackets(all, at) {
  let depth = 0;
  for (let end = at; end < all.length; end += 1) {
    // In (x\in(0,5]) the inner pair isn't alike.
    if (/^[([]$/.test(all[end])) {
      depth += 1;
    } else if (/^[)\]]$/.test(all[end])) {
      depth -= 1;
    }
    if (depth === 0) {
      return all.slice(at + 1, end).join('');
    }
  }
  return '';
}

function withoutSpace(latex) {
  const part = tokens(latex);
  while (part.length > 0 && space.test(part[0])) {
    part.shift();
  }
  while (part.length > 0 && (space.test(part.at(-1)) || part.at(-1) === '\\right')) {
    part.pop();
  }
  return part.join('');
}

/** The two sides of x\in A or 0<x, or more, and the signs between them. */
const compared = (part) => split(part, (token) => comparison.test(token), trimmed);
const isNumber = (latex) => latex.trim() !== '' && lettersUsed([latex.replaceAll('\\pi', '')]).used.size === 0;

/** The letters in some LaTeX, each with its label, such as x_{1}. Words don't count, and \pi and e are numbers. */
function namesIn(latex) {
  const all = piecesOf(latex);
  const names = new Set();
  let at = 0;
  while (at < all.length) {
    if (all[at] === '\\text') {
      at = groupEnd(all, at);
    } else if (oneLetter.test(all[at]) && all[at + 1] === '_') {
      const end = groupEnd(all, at + 2);
      names.add(`${all[at]}_{${insideGroup(all, at + 2, end).join('')}}`);
      at = end;
    } else {
      if (oneLetter.test(all[at]) && all[at] !== 'e' && all[at] !== '\\pi') {
        names.add(all[at]);
      }
      at += 1;
    }
  }
  return [...names];
}

/**
 * The conditions in a line as a list of { latex, names, isWhole, isList }, or null if it has no sign for one. `latex`
 * uses only the signs the step checker reads, or is null if that can't be done, or if it is words such as
 * "is an integer".
 * `names` has the letters it is about. With `isWhole`, `latex` is what stands for a whole number.
 * `isList` is true for a list of numbers, such as x\in\{2,3\}. Those may be the answers of a problem instead.
 */
export function conditions(latex) {
  if (!compares.test(latex)) {
    return null;
  }
  const parts = partsOf(latex);
  const found = [];
  // The x in x,y>0, until its sign comes.
  let waiting = [];
  let last = null;
  const add = (part, about = part, isList = false) => found.push({ latex: part, names: namesIn(about), isWhole: false, isList });
  for (const { latex: part, limit, isResult } of parts) {
    if (limit) {
      // "n is an integer" is about n. Other words may be about every letter in the line.
      let names = namesIn(latex);
      if (waiting.length > 0) {
        names = waiting.flatMap(namesIn);
        waiting = [];
      }
      for (const name of names) {
        found.push({ latex: null, names: [name], isWhole: false, isList: false });
      }
      continue;
    }
    const { pieces, splitters } = compared(part.replace(/^-\\infty(?:<|\\le )|(?:<|\\le )\+?\\infty$/g, ''));
    if (splitters.length === 0) {
      if (last?.splitters.at(-1) === '\\ne' && isNumber(part)) {
        add(`${last.pieces[0]}\\ne ${part}`);
      } else if (nameOf(piecesOf(part)) !== null) {
        waiting.push(part);
      }
      continue;
    }
    last = { pieces, splitters };
    if (pieces.includes('') || part.startsWith('\\{')) {
      add(null, part);
      continue;
    }
    const subjects = [pieces[0]];
    if (nameOf(piecesOf(pieces[0])) !== null) {
      subjects.push(...waiting);
    }
    waiting = [];
    for (const subject of subjects) {
      if (splitters.includes('\\in') || splitters.includes('\\notin')) {
        addSet(subject, splitters[0], pieces.slice(1).join(' '), isResult, add, found);
      } else if (splitters[0] === '\\ne' && splitters.length === 1) {
        addExcluded(subject, pieces[1], add);
      } else {
        add(subject + part.slice(part.indexOf(pieces[0]) + pieces[0].length));
      }
    }
  }
  return found;
}

/** The equations in a line, each on its own: both of them in \text{Solve }x^{2}=4\Rightarrow x=\pm2. */
export function equationsIn(latex) {
  if (!latex.includes('=')) {
    return [];
  }
  const found = [];
  for (const { latex: part, limit } of partsOf(latex)) {
    if (!limit && part.includes('=') && compared(part).splitters.length === 0) {
      found.push(part);
    }
  }
  return found;
}

/** x\ne\pm2 and x\ne2\lor-2 rule out both numbers, although the signs say that one is enough. */
function addExcluded(subject, numbers, add) {
  for (const choice of split(numbers, (token) => token === '\\lor', trimmed).pieces) {
    if (/\\(?:pm|mp)(?![a-zA-Z])/.test(choice)) {
      add(`${subject}\\ne ${choice.replace(/\\(?:pm|mp)(?![a-zA-Z])/g, '+')}`);
      add(`${subject}\\ne ${choice.replace(/\\(?:pm|mp)(?![a-zA-Z])/g, '-')}`);
    } else {
      add(`${subject}\\ne ${choice}`);
    }
  }
}

/** The numbers in \{2,3\} or \{2\}\cup\{3\}, or null for another set. */
function listedIn(set) {
  const numbers = [];
  for (const part of set.split('\\cup')) {
    if (/^\\(?:emptyset|varnothing)$/.test(part)) {
      continue;
    }
    if (!part.startsWith('\\{') || !part.endsWith('\\}')) {
      return null;
    }
    const { pieces } = split(part.slice(2, -2), (token) => token === ',' || token === ';');
    if (pieces.length === 1 && pieces[0] === '') {
      continue;
    }
    if (!pieces.every(isNumber)) {
      return null;
    }
    numbers.push(...pieces);
  }
  return numbers;
}

/**
 * Writes x\in(0,5] as 0<x\le5. A union gives a choice, and \mathbb{R} says nothing. Neither does a list of
 * numbers that the line works out from something else, nor one without numbers.
 */
function addSet(subject, sign, written, isResult, add, found) {
  const set = piecesOf(written).join('');
  const excluded = set.match(/^(\\mathbb\{?R\}?(?:\\setminus|\\backslash))?\\\{([^{}]*)\\\}$/);
  if (excluded && (sign === '\\notin' || excluded[1])) {
    for (const number of excluded[2].split(',')) {
      addExcluded(subject, number, add);
    }
    return;
  }
  if (sign === '\\in') {
    const numbers = listedIn(set);
    if (numbers !== null) {
      if (numbers.length > 0 && !isResult) {
        const text = numbers.map((number) => `${subject}=${number}`).join('\\lor ');
        add(text, text, true);
      }
      return;
    }
    if (/^\\mathbb\{?[RC]\}?$/.test(set)) {
      return;
    }
    const whole = set.match(/^\\mathbb\{?[ZN]\}?(\^\{?\+\}?|_\{>0\})?$/);
    if (whole) {
      found.push({ latex: subject, names: namesIn(subject), isWhole: true, isList: false });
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
