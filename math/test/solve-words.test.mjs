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

const answers = table(words, '| Code | When | On the page | VoiceOver adds |');
const notes = table(words, '| When | On the page |');
const problems = table(words, '| Code | On the page |');

test('every outcome and reason has words, and no others do', () => {
  const fields = new Map(table(readme, '| Field | Meaning |').map(([field, meaning]) => [field, meaning]));
  const outcomes = codesIn(fields.get('`outcome`')).filter((code) => code !== 'solve');
  const reasons = codesIn(fields.get('`reason`')).filter((code) => code !== 'outcome' && code !== 'none');
  assert.equal(outcomes.length, 4);
  assert.equal(reasons.length, 1);
  // `several` and `infinite` each have two rows, because the words depend on the answer.
  const expected = [...outcomes, ...reasons, 'several', 'infinite'].sort();
  assert.deepEqual(answers.flatMap(([code]) => codesIn(code)).sort(), expected);
  assert.equal(new Set(answers.map(([code, when]) => `${code} ${when}`)).size, expected.length, 'two rows look the same');
});

test('every problem has words once, and no others do', () => {
  const expected = table(readme, '| `problem` | Meaning | Example |').flatMap(([code]) => codesIn(code));
  assert.ok(expected.length >= 14);
  assert.deepEqual(problems.flatMap(([code]) => codesIn(code)).sort(), expected.sort());
});

test('all words are there, and none is longer than 60 characters', () => {
  const checkWords = (cell) => {
    assert.match(cell, /^`[^`]+`$/, `not in backticks: ${cell}`);
    assert.match(cell.replace(/\{.*?\}/g, ''), /\p{L}/u, `no words: ${cell}`);
    assert.ok(cell.length - 2 <= 60, `too long: ${cell}`);
  };
  for (const [code, , page, voiceOver] of answers) {
    // The solutions themselves are on the page, so `one` needs no words and `several` only needs them for VoiceOver.
    const [needed, other] = code === '`several`' ? [voiceOver, page] : [page, voiceOver];
    if (code !== '`one`' || needed !== 'nothing') {
      checkWords(needed);
    }
    if (other !== 'nothing') {
      checkWords(other);
    }
  }
  assert.deepEqual(notes.map(([when]) => codesIn(when)[0]), ['assuming', 'latex']);
  for (const [, page] of [...notes, ...problems]) {
    checkWords(page);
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

  assert.equal(solve('x^{2}=a^{2}').latex, 'x=a\\lor x=-a');
  assert.equal(solve('x^{2}=e^{2}').latex, 'x=-e\\lor x=e');
  assert.match(solve('(x-1)(x^{3}-3x+1)=0').latex, /\\approx.*\\lor x=1\\lor/);

  const three = solve('x^{3}-3x+1=0');
  assert.equal(three.latex.split('\\lor').length, 3);
  assert.ok(three.latex.includes('\\approx'));
  assert.equal(three.decimal, null);
  assert.equal(solve('ax^{2}+bx+c=0').assuming.length, 2);
});

// Cases that easily make the words untrue. Read the words again if one of these changes.
test('the calculator returns these problems for the cases the words must fit', () => {
  const matrix = '\\begin{pmatrix}1&2&3\\\\4&5&6\\end{pmatrix}';
  const cases = [
    ['not-an-equation', 'solve', 'x+2', 'x=', '2x+3=7='],
    ['not-an-expression', 'simplify', 'x=2', 'x>2', 'x\\approx2'],
    ['sizes', 'determinant', matrix],
    ['sizes', 'simplify', `${matrix}+1`],
    ['depends', 'solve', 'x=x+k', 'x=x+\\frac{1}{k}'],
    ['ambiguous', 'differentiate', '3'],
    ['undefined', 'simplify', '\\frac{1}{0}', '\\int_{1}^{\\infty}\\frac{1}{x}\\,dx'],
  ];
  for (const [problem, asked, ...lines] of cases) {
    for (const line of lines) {
      assert.equal(calculate({ lines: [line], asked }).problem, problem, `${asked} ${line}`);
    }
  }
  // The line has a letter, but not the one that was asked for.
  assert.equal(calculate({ lines: ['x+1=2'], asked: 'solve', variable: 'y' }).problem, 'nothing-to-solve');
});
