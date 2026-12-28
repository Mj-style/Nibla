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
/** The name a line such as a=5 or y=2x+3 gives a meaning to, if it does. */
export function definedName(latex) {
  const { relations } = readLine(latex);
  const { sides, signs } = first(latex);
  return relations.length === 1 && signs.length > 0 && signs.every((s) => s === '=') && name.test(sides[0]) ? sides[0] : null;
}
