// Runs the LaTeX in our examples through the real math engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ComputeEngine } from '@cortex-js/compute-engine';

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

test("the example hint's proof is true", () => {
  const { step, proof } = read('typed-slip').hints[0];
  const x = engine.parse(proof.values.x);
  const values = (latex) => latex.split('=').map((side) => engine.parse(side).subs({ x }).evaluate().latex);
  assert.deepEqual(values(step.from[0].latex), proof.from[0]);
  assert.deepEqual(values(step.to.latex), proof.to);
  assert.equal(proof.from[0][0], proof.from[0][1]);
  assert.notEqual(proof.to[0], proof.to[1]);
});
