// Checks docs/solve-words.md: every code that math/README.md lists has words, and none is too long.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
const readme = read('../README.md');
const words = read('../../docs/solve-words.md');

/** The cells of each row of the table under this header. */
function table(text, header) {
  const lines = text.split('\n');
  const start = lines.indexOf(header);
  assert.notEqual(start, -1, `no table with the header ${header}`);
  const rows = [];
  for (const line of lines.slice(start + 2)) {
    if (!line.startsWith('|')) {
      break;
    }
    rows.push(line.split('|').slice(1, -1).map((cell) => cell.trim()));
  }
  return rows;
}

const codesIn = (text) => [...text.matchAll(/`([a-z-]+)`/g)].map(([, code]) => code);
const sorted = (codes) => [...new Set(codes)].sort();

const answers = table(words, '| Code | When | On the page | VoiceOver adds |');
const notes = table(words, '| When | On the page |');
const problems = table(words, '| Code | On the page |');

test('every outcome and reason has words, and no others do', () => {
  const fields = new Map(table(readme, '| Field | Meaning |').map(([field, meaning]) => [field, meaning]));
  const outcomes = codesIn(fields.get('`outcome`')).filter((code) => code !== 'solve');
  const reasons = codesIn(fields.get('`reason`').split('Then it is')[1]);
  assert.equal(outcomes.length, 4);
  assert.equal(reasons.length, 1);
  assert.deepEqual(sorted(answers.flatMap(([code]) => codesIn(code))), sorted([...outcomes, ...reasons]));
});

test('every problem has words once, and no others do', () => {
  const expected = table(readme, '| `problem` | Meaning | Example |').flatMap(([code]) => codesIn(code));
  assert.ok(expected.length >= 14);
  assert.deepEqual(problems.flatMap(([code]) => codesIn(code)).sort(), expected.sort());
});

test('all words are there, and none is longer than 60 characters', () => {
  const cells = [...answers.flatMap((row) => row.slice(2)), ...notes.map((row) => row[1]), ...problems.map((row) => row[1])];
  for (const cell of cells) {
    if (cell === 'nothing') {
      continue;
    }
    assert.match(cell, /^`[^`]+`$/, `not words in backticks: ${cell}`);
    assert.ok(cell.length - 2 <= 60, `too long: ${cell}`);
  }
});

// The document tells the app how to choose between two rows with the same code.
test('the calculator returns what the document says to look for', () => {
  const solve = (...lines) => calculate({ lines, asked: 'solve' });
  assert.equal(solve('x=x').latex, null);
  assert.deepEqual(solve('x+y=x+y').free, ['x', 'y']);
  assert.equal(solve('x+y=x+y').latex, null);
  assert.equal(solve('x+y+z=3').latex, 'x=-y-z+3');
  assert.deepEqual(solve('x+y+z=3').free, ['y', 'z']);

  const three = solve('x^{3}-3x+1=0');
  assert.equal(three.latex.split('\\lor').length, 3);
  assert.ok(three.latex.includes('\\approx'));
  assert.equal(three.decimal, null);
  assert.equal(solve('ax^{2}+bx+c=0').assuming.length, 2);
});
