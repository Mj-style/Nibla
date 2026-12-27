// Finds everything wrong with a page, a hint or a checker's answer.
// The schemas check shapes. The code below checks what a schema can't,
// such as whether a line's strokes are really on the page.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import Ajv2020 from 'ajv/dist/2020.js';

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
  let depth = 0;
  const edges = new Set([0]);
  for (const [token] of latex.matchAll(/\\[a-zA-Z]+|\\.|./g)) {
    if (at >= start && at < end) {
      if (token === '{') depth += 1;
      if (token === '}') depth -= 1;
      if (depth < 0) return 'closes a brace it did not open';
    }
    at += token.length;
    edges.add(at);
  }
  if (!edges.has(start) || !edges.has(end)) return 'cuts a LaTeX command in half';
  return depth === 0 ? null : 'leaves a brace open';
}

export function hintProblems(hint) {
  const shape = shapeProblems('hint', hint);
  if (shape.length) return shape;
  const found = [];
  const { step, proof } = hint;
  const quotes = [...step.from, step.to];
  if (new Set(quotes.map((q) => q.line)).size !== quotes.length) found.push(`hint ${hint.id}: the step uses a line twice`);
  for (const part of hint.parts) {
    const quote = quotes.find((q) => q.line === part.line);
    if (!quote) found.push(`hint ${hint.id}: a part points at a line outside the step`);
    else {
      const problem = rangeProblem(part.at, quote.latex);
      if (problem) found.push(`hint ${hint.id}: a part ${problem}`);
    }
  }
  if (proof.from.length !== step.from.length) found.push(`hint ${hint.id}: the proof needs one entry for each line in from`);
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

  const ids = [page, ...page.items, ...page.lines, ...page.hints].map((thing) => thing.id);
  for (const id of new Set(ids.filter((id, i) => ids.indexOf(id) !== i))) found.push(`id ${id} is used twice`);

  if (page.changed < page.created) found.push('changed is before created');
  if (page.size === null && page.paper.kind === 'file') found.push('an endless page cannot have a file as its paper');

  const strokes = new Set(page.items.filter((i) => i.kind === 'stroke').map((s) => s.id));
  const lines = new Map(page.lines.map((l) => [l.id, l]));
  for (const stroke of page.items) found.push(...strokeProblems(stroke));

  const owner = new Map();
  for (const line of page.lines) {
    for (const id of line.strokes ?? []) {
      if (!strokes.has(id)) found.push(`line ${line.id}: stroke ${id} is not on the page`);
      if (owner.has(id)) found.push(`stroke ${id} belongs to two lines`);
      owner.set(id, line.id);
    }
    for (const symbol of line.reading?.symbols ?? []) {
      const problem = rangeProblem(symbol.at, line.reading.latex);
      if (problem) found.push(`line ${line.id}: a symbol ${problem}`);
      if (symbol.strokes.some((id) => !line.strokes?.includes(id))) found.push(`line ${line.id}: a symbol uses a stroke from outside the line`);
    }
    for (const ref of line.follows) {
      if (ref.page === page.id) found.push(`line ${line.id}: leave out page when the line is on this page`);
      if (!ref.page && !lines.has(ref.line)) found.push(`line ${line.id}: follows a line that is not on the page`);
    }
    if (followsItself(line, lines)) found.push(`line ${line.id}: follows itself`);
  }

  for (const hint of page.hints) {
    found.push(...hintProblems(hint));
    const { from, to } = hint.step;
    if (to.page) found.push(`hint ${hint.id}: belongs on the page that holds its last line`);
    for (const quote of [...from, to]) {
      if (quote.page === page.id) found.push(`hint ${hint.id}: leave out page when the line is on this page`);
      if (quote.page) continue;
      const line = lines.get(quote.line);
      if (!line) found.push(`hint ${hint.id}: line ${quote.line} is not on the page`);
      else if (line.reading?.latex !== quote.latex) found.push(`hint ${hint.id}: out of date, line ${quote.line} has changed`);
    }
    const names = (refs) => refs.map((r) => r.line).sort().join();
    const line = lines.get(to.line);
    if (line && names(line.follows) !== names(from)) found.push(`hint ${hint.id}: its step no longer matches what the line follows`);
  }
  return found;
}

function followsItself(line, lines) {
  const seen = new Set();
  const queue = line.follows.map((r) => r.line);
  while (queue.length) {
    const id = queue.pop();
    if (id === line.id) return true;
    if (seen.has(id)) continue;
    seen.add(id);
    queue.push(...(lines.get(id)?.follows ?? []).map((r) => r.line));
  }
  return false;
}

// node validate.mjs page.json [more.json]
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  for (const file of process.argv.slice(2)) {
    const problems = pageProblems(JSON.parse(readFileSync(file, 'utf8')));
    console.log(problems.length ? `${file}\n  ${problems.join('\n  ')}` : `${file}: fine`);
    if (problems.length) process.exitCode = 1;
  }
}
