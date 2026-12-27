// Runs the LaTeX in our examples through the real math engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ComputeEngine } from '@cortex-js/compute-engine';
import { proofProblems } from '../proof.mjs';

const read = (name) => JSON.parse(readFileSync(new URL(`../examples/${name}.json`, import.meta.url), 'utf8'));
const engine = new ComputeEngine();
const head = (parsed) => [parsed.json].flat()[0];
const { works, traps } = read('latex');

for (const [latex, meaning] of works) {
  test(`the engine reads ${latex} as ${meaning}`, () => {
    const parsed = engine.parse(latex);
    assert.ok(parsed.isValid);
    assert.equal(head(parsed), meaning);
  });
}

// If one of these fails after an engine update, the trap may be gone. Update the list.
for (const [latex, wrongMeaning] of traps) {
  test(`the engine still trips on ${latex}`, () => assert.equal(head(engine.parse(latex)), wrongMeaning));
}

const hints = [...read('typed-slip').hints, ...read('more-slips').hints];
for (const hint of hints) {
  test(`the proof about ${hint.step.to.latex} is true`, () => assert.deepEqual(proofProblems(hint), []));
}

const wrong = [
  ['the new line is true', (h) => (h.step.to.latex = '2x-6=10'), /is true/],
  ['the numbers are made up', (h) => (h.proof.to = [['10', '10']]), /does not come to/],
  ['the first line is false', (h) => (h.proof.values.x = '7'), /is false/],
  ['a variable has no value', (h) => (h.proof.values = {}), /no value for x/],
  ['a side is missing', (h) => (h.proof.to = [['22']]), /does not come to/],
  ['a side is not a number', (h) => (h.step.to.latex = '\\frac{1}{x-8}=10'), /not a real number/],
];
for (const [what, change, complaint] of wrong) {
  test(`rejects a proof when ${what}`, () => {
    const hint = structuredClone(hints[0]);
    change(hint);
    assert.match(proofProblems(hint).join('\n'), complaint);
  });
}

test('rejects a proof when another case covers the numbers', () => {
  const hint = structuredClone(hints[1]);
  hint.step.beside[0].latex = 'x=-2';
  hint.proof.beside = [[['-2', '-2']]];
  assert.match(proofProblems(hint).join('\n'), /covers these numbers/);
});

test('setting an expression equal to something is not a slip', () => {
  const hint = structuredClone(hints[0]);
  hint.step.from[0].latex = 'x^{2}-4';
  hint.step.to.latex = 'x^{2}-4=0';
  hint.proof = { values: { x: '3' }, from: [[['5']]], to: [['5', '0']] };
  assert.match(proofProblems(hint).join('\n'), /does not continue/);
});
