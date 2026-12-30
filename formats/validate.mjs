// Finds mistakes in a page, a hint or a checker's answer. It doesn't redo the
// math in a proof: proof.mjs does that.
// The schemas check shapes. The code below checks what a schema can't,
// such as whether a line's strokes are really on the page.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import Ajv2020 from 'ajv/dist/2020.js';
import { isCondition, isStatement, readLine, tokens } from './latex.mjs';

const ajv = new Ajv2020({ allErrors: true });
for (const name of ['page', 'line', 'hint', 'check']) {
  ajv.addSchema(JSON.parse(readFileSync(new URL(`${name}.schema.json`, import.meta.url), 'utf8')), name);
}

function shapeProblems(name, value) {
  const check = ajv.getSchema(name);
  return check(value) ? [] : check.errors.map((e) => `${e.instancePath || '/'} ${e.message}`);
}

/** Turns a first value plus differences back into plain values. */
export function decode(channel) {
  let sum = 0;
  return channel.map((step) => (sum += step));
}

const limits = {
  x: [-1e9, 1e9],
  y: [-1e9, 1e9],
  force: [0, 1000],
  altitude: [0, 90],
  azimuth: [0, 359],
  roll: [-180, 180],
  width: [0, 1e9],
};

function strokeProblems(stroke) {
  const found = [];
  const { points } = stroke;
  for (const [name, channel] of Object.entries(points)) {
    if (channel.length !== points.x.length) found.push(`stroke ${stroke.id}: ${name} has a different number of points from x`);
    const [low, high] = limits[name] ?? [0, Infinity];
    if (decode(channel).some((v) => v < low || v > high)) found.push(`stroke ${stroke.id}: ${name} goes outside ${low} to ${high}`);
  }
  if (points.t[0] !== 0) found.push(`stroke ${stroke.id}: t must start at 0`);
  if (points.t.some((step) => step < 0)) found.push(`stroke ${stroke.id}: t goes backwards`);
  return found;
}

/** A range must cover whole LaTeX commands and close every brace it opens. */
export function rangeProblem([start, end], latex) {
  if (start >= end || end > latex.length) return 'is empty or runs past the end';
  let at = 0;
  const open = [];
  const edges = new Set([0]);
  for (const token of tokens(latex)) {
    if (at >= start && at < end) {
      if (token === '{' || token.startsWith('\\begin{')) open.push(token);
      if (token === '}' && open.pop() !== '{') return 'closes a brace it did not open';
      if (token.startsWith('\\end{') && open.pop() !== token.replace('end', 'begin')) return 'closes a block it did not open';
    }
    at += token.length;
    edges.add(at);
  }
  if (!edges.has(start) || !edges.has(end)) return 'cuts a LaTeX command in half';
  return open.length === 0 ? null : 'leaves a brace or block open';
}

export function hintProblems(hint) {
  const shape = shapeProblems('hint', hint);
  if (shape.length) return shape;
  const found = [];
  const { step, proof } = hint;
  const quotes = [...step.from, ...(step.earlier ?? []), ...(step.beside ?? []), step.to];
  if (new Set(quotes.map((q) => q.line)).size !== quotes.length) found.push(`hint ${hint.id}: the step uses a line twice`);
  for (const part of hint.parts) {
    const quote = quotes.find((q) => q.line === part.line);
    if (!quote) found.push(`hint ${hint.id}: a part points at a line outside the step`);
    else {
      const problem = rangeProblem(part.at, quote.latex);
      if (problem) found.push(`hint ${hint.id}: a part ${problem}`);
    }
  }
  for (const group of ['from', 'earlier', 'beside']) {
    if ((proof[group] ?? []).length !== (step[group] ?? []).length) found.push(`hint ${hint.id}: the proof needs one entry for each line in ${group}`);
  }
  return found;
}

export function checkProblems(answer) {
  const shape = shapeProblems('check', answer);
  return shape.length || !answer.hint ? shape : hintProblems(answer.hint);
}

export function pageProblems(page) {
  const shape = shapeProblems('page', page);
  if (shape.length) return shape;
  const found = [];

  const strokeItems = page.items.filter((item) => item.kind === 'stroke');
  const seen = new Set();
  for (const { id } of [page, ...strokeItems, ...page.lines, ...page.hints]) {
    if (seen.has(id)) found.push(`id ${id} is used twice`);
    seen.add(id);
  }

  if (page.changed < page.created) found.push('changed is before created');
  if (page.size === null && page.paper.kind === 'file') found.push('an endless page cannot have a file as its paper');

  const { margin } = page.paper;
  if (margin && page.size === null) found.push('an endless page cannot have a margin line');
  if (margin && page.size && margin.x >= page.size.width) found.push('the margin line must be inside the page');

  const strokes = new Set(strokeItems.map((s) => s.id));
  const lines = new Map(page.lines.map((l) => [l.id, l]));
  for (const stroke of strokeItems) found.push(...strokeProblems(stroke));

  const drawn = page.items.filter((item) => item.kind === 'line').map((item) => item.line);
  const shouldDraw = page.lines.filter((line) => line.source !== 'handwritten').map((line) => line.id);
  if ([...drawn].sort().join() !== [...shouldDraw].sort().join()) {
    found.push('items must place each typed or calculated line once, and no other line');
  }

  const owner = new Map();
  for (const line of page.lines) {
    for (const id of line.strokes ?? []) {
      if (!strokes.has(id)) found.push(`line ${line.id}: stroke ${id} is not on the page`);
      if (owner.has(id)) found.push(`stroke ${id} belongs to two lines`);
      owner.set(id, line.id);
    }
    const symbols = line.reading?.symbols ?? [];
    const inOrder = symbols.map((symbol) => symbol.at).sort((a, b) => a[0] - b[0]);
    if (inOrder.some((at, i) => i > 0 && at[0] < inOrder[i - 1][1])) found.push(`line ${line.id}: two symbols overlap`);
    for (const symbol of symbols) {
      const problem = rangeProblem(symbol.at, line.reading.latex);
      if (problem) found.push(`line ${line.id}: a symbol ${problem}`);
      if (symbol.strokes.some((id) => !line.strokes?.includes(id))) found.push(`line ${line.id}: a symbol uses a stroke from outside the line`);
    }
    for (const ref of line.follows) {
      if (ref.page === page.id) found.push(`line ${line.id}: leave out page when the line is on this page`);
      if (!ref.page && !lines.has(ref.line)) found.push(`line ${line.id}: follows a line that is not on the page`);
    }
    for (const condition of line.assuming ?? []) {
      if (!isCondition(condition)) found.push(`line ${line.id}: ${condition} is not a condition, such as x\\ne1`);
    }
    if (followsItself(line, lines)) found.push(`line ${line.id}: follows itself`);
  }

  const marked = new Set();
  for (const hint of page.hints) {
    found.push(...hintProblems(hint));
    const { from, earlier = [], beside = [], to } = hint.step;
    if (marked.has(to.line)) found.push(`hint ${hint.id}: line ${to.line} already has a hint`);
    marked.add(to.line);
    if (to.page) found.push(`hint ${hint.id}: belongs on the page that holds its last line`);
    for (const quote of [...from, ...earlier, ...beside, to]) {
      if (quote.page === page.id) found.push(`hint ${hint.id}: leave out page when the line is on this page`);
      if (quote.page) continue;
      const line = lines.get(quote.line);
      if (!line) found.push(`hint ${hint.id}: line ${quote.line} is not on the page`);
      else if (line.reading?.latex !== quote.latex) found.push(`hint ${hint.id}: out of date, line ${quote.line} has changed`);
    }
    const names = (refs) => refs.map((r) => `${r.page ?? ''}/${r.line}`);
    const line = lines.get(to.line);
    const same = (a, b) => names(a).join() === names(b).join();
    if (line && !same(line.follows, from)) found.push(`hint ${hint.id}: its step no longer matches what the line follows`);
    const others = page.lines.filter((l) => l.id !== to.line && l.source !== 'calculated' && same(l.follows, from));
    if (names(others.map((l) => ({ line: l.id }))).sort().join() !== names(beside).sort().join()) {
      found.push(`hint ${hint.id}: beside must list the other lines that follow the same lines`);
    }

    const above = [...ancestors(from, lines)].filter((id) => !from.some((quote) => quote.line === id));
    const latexOf = (id) => lines.get(id)?.reading?.latex;
    const missing = above.filter((id) => latexOf(id) && isStatement(latexOf(id)) && !earlier.some((quote) => quote.line === id));
    if (missing.length) found.push(`hint ${hint.id}: earlier must list line ${missing.join(', ')}`);

    const conditions = new Set([...from.map((q) => q.line), ...above].flatMap((id) => lines.get(id)?.assuming ?? []));
    // Lines on other pages can't be looked up here, so extra conditions are allowed.
    const dropped = [...conditions].filter((condition) => !hint.step.assuming?.includes(condition));
    if (dropped.length) found.push(`hint ${hint.id}: assuming must list ${dropped.join(', ')}`);

    const stepLines = new Set([...from, ...earlier, ...beside, to].map((quote) => quote.line));
    const used = new Set([...from, to].flatMap((quote) => usedLetters(quote.latex)));
    for (const other of page.lines) {
      if (other.follows.length > 0 || !other.reading || stepLines.has(other.id)) {
        continue;
      }
      const defined = definition(other.reading.latex);
      if (defined && used.has(defined.letter)) {
        found.push(`hint ${hint.id}: line ${other.id} defines ${defined.name}, but the step does not follow it`);
      }
    }
  }
  return found;
}

// One letter: a plain one, or a Greek one such as \theta or \Delta. Not a function such as \sin.
const letter = String.raw`(?:[a-zA-Z]|\\(?:[aA]lpha|[bB]eta|[gG]amma|[dD]elta|(?:var)?[eE]psilon|[zZ]eta|[eE]ta|(?:var)?[tT]heta|[iI]ota|(?:var)?[kK]appa|[lL]ambda|[mM]u|[nN]u|[xX]i|(?:var)?[pP]i|(?:var)?[rR]ho|(?:var)?[sS]igma|[tT]au|[uU]psilon|(?:var)?[pP]hi|[cC]hi|[pP]si|[oO]mega|ell|hbar))`;
const onlyLetter = new RegExp(`^${letter}$`);
// y, y_{1}, v_{\max}, y', f(x) or f'(x). The first group is the letter.
const definable = new RegExp(String.raw`^(${letter})(?:_(?:\w|\\[a-zA-Z]+|\{[^{}]+\}))?'*(?:\s*\(${letter}\))?$`);

/** The name a line gives a meaning to, and its letter, or null. For f(x)=2x that is f(x) and f. */
function definition(latex) {
  const { relations } = readLine(latex);
  if (relations.length !== 1) {
    return null;
  }
  const { sides, signs } = relations[0];
  const match = sides[0].match(definable);
  if (!match || signs.length === 0 || signs.some((sign) => sign !== '=')) {
    return null;
  }
  return { name: sides[0], letter: match[1] };
}

/** The letters a line uses. Words in \text, and labels such as the f in x_{f}, don't count. */
function usedLetters(latex) {
  const all = tokens(latex).filter((token) => token.trim() !== '');
  const used = [];
  let at = 0;
  while (at < all.length) {
    const token = all[at];
    const next = groupEnd(all, at + 1);
    if (token === '\\text') {
      at = next;
    } else if (token === '_' && onlyLetter.test(all[at - 1]) && !all.slice(at, next).some((part) => /^[-+=]$/.test(part))) {
      // Only below a letter: the a in \int_{a} or \log_a is really used, and so is the n in x_{n+1}.
      at = next;
    } else {
      if (onlyLetter.test(token)) {
        used.push(token);
      }
      at += 1;
    }
  }
  return used;
}

/** Where the group that starts here ends: after its last brace, or after one token if it has none. */
function groupEnd(all, start) {
  let depth = 0;
  for (let at = start; at < all.length; at += 1) {
    if (all[at] === '{') {
      depth += 1;
    } else if (all[at] === '}') {
      depth -= 1;
    }
    if (depth === 0) {
      return at + 1;
    }
  }
  return all.length;
}

const followsItself = (line, lines) => ancestors(line.follows, lines).has(line.id);

/** Every line reached by following `refs` back up the page. */
function ancestors(refs, lines) {
  const seen = new Set();
  const queue = refs.map((r) => r.line);
  while (queue.length) {
    const id = queue.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    queue.push(...(lines.get(id)?.follows ?? []).map((r) => r.line));
  }
  return seen;
}

// node validate.mjs page.json [more.json]
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  for (const file of process.argv.slice(2)) {
    const problems = pageProblems(JSON.parse(readFileSync(file, 'utf8')));
    console.log(problems.length ? `${file}\n  ${problems.join('\n  ')}` : `${file}: fine`);
    if (problems.length) process.exitCode = 1;
  }
}
