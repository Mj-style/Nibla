import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { checkProblems, decode, pageProblems, rangeProblem } from '../validate.mjs';

const read = (name) => JSON.parse(readFileSync(new URL(`../examples/${name}.json`, import.meta.url), 'utf8'));
const otherId = '00000000-0000-4000-8000-000000009999';

for (const name of ['empty-whiteboard', 'typed-slip', 'handwritten-on-pdf']) {
  test(`${name} is a good page`, () => assert.deepEqual(pageProblems(read(name)), []));
}

// Each case breaks a good page in one way and names the complaint it must cause.
const breaks = [
  ['typed-slip', 'a newer version number', (p) => (p.version = 2), /version/],
  ['typed-slip', 'a misspelled field', (p) => (p.lines[0].reeding = 1), /additional/],
  ['typed-slip', 'one id used twice', (p) => (p.lines[1].id = p.lines[0].id), /used twice/],
  ['typed-slip', 'text that is not ASCII', (p) => (p.lines[0].reading.latex = 'x≤2'), /pattern/],
  ['typed-slip', 'a typed line with no reading', (p) => delete p.lines[0].reading, /reading/],
  ['typed-slip', 'an answer nobody asked for', (p) => delete p.lines[2].asked, /asked/],
  ['typed-slip', 'a line that follows a missing line', (p) => (p.lines[3].follows = [{ line: otherId }]), /not on the page/],
  ['typed-slip', 'lines that follow each other', (p) => (p.lines[0].follows = [{ line: p.lines[1].id }]), /follows itself/],
  ['typed-slip', 'a hint with no proof', (p) => delete p.hints[0].proof, /proof/],
  ['typed-slip', 'a hint about a line that changed', (p) => (p.lines[1].reading.latex = '2x-6=10'), /out of date/],
  ['typed-slip', 'a hint about a step that changed', (p) => (p.lines[1].follows = []), /no longer matches/],
  ['typed-slip', 'a hint part outside its step', (p) => (p.hints[0].parts[0].line = otherId), /outside the step/],
  ['typed-slip', 'a hint part past the end', (p) => (p.hints[0].parts[0].at = [3, 40]), /past the end/],
  ['handwritten-on-pdf', 'a file on an endless page', (p) => (p.size = null), /endless/],
  ['handwritten-on-pdf', 'a page number of 0', (p) => (p.paper.page = 0), /page/],
  ['handwritten-on-pdf', 'channels of different lengths', (p) => p.items[0].points.force.pop(), /different number/],
  ['handwritten-on-pdf', 'time going backwards', (p) => (p.items[0].points.t[2] = -1), /backwards/],
  ['handwritten-on-pdf', 'force above the maximum', (p) => (p.items[0].points.force[1] = 900), /force goes outside/],
  ['handwritten-on-pdf', 'a line using an erased stroke', (p) => p.items.shift(), /not on the page/],
  ['handwritten-on-pdf', 'a stroke in two lines', (p) => p.lines.push({ ...p.lines[0], id: otherId }), /two lines/],
  ['handwritten-on-pdf', 'a symbol outside the LaTeX', (p) => (p.lines[0].reading.symbols[0].at = [3, 4]), /past the end/],
];
for (const [name, what, change, complaint] of breaks) {
  test(`catches ${what}`, () => {
    const page = read(name);
    change(page);
    assert.match(pageProblems(page).join('\n'), complaint);
  });
}

test('a slip needs a hint, and nothing else may carry one', () => {
  const hint = read('typed-slip').hints[0];
  assert.deepEqual(checkProblems({ verdict: 'slip', hint }), []);
  assert.deepEqual(checkProblems({ verdict: 'unsure' }), []);
  assert.notDeepEqual(checkProblems({ verdict: 'slip' }), []);
  assert.notDeepEqual(checkProblems({ verdict: 'holds', hint }), []);
});

test('differences add back up to the real values', () => {
  assert.deepEqual(decode([9000, 210, -10]), [9000, 9210, 9200]);
});

test('a range covers whole commands and closed braces', () => {
  const latex = '\\frac{1}{8}+x';
  assert.equal(rangeProblem([0, 11], latex), null);
  assert.equal(rangeProblem([6, 7], latex), null);
  assert.match(rangeProblem([2, 11], latex), /in half/);
  assert.match(rangeProblem([5, 7], latex), /open/);
});
