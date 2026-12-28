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

// A step, numbers for it, and what each line comes to. Lines are joined by arrows in the test name.
const replay = (from, to, values, fromWorked, toWorked, more = {}) => {
  const quote = (latex) => ({ latex });
  const step = { from: from.map(quote), to: quote(to) };
  const proof = { values, from: fromWorked, to: toWorked };
  for (const [group, [lines, worked]] of Object.entries(more)) {
    step[group] = lines.map(quote);
    proof[group] = worked;
  }
  return proofProblems({ step, proof }).join('\n');
};

const realSlips = [
  [['4x-[5x-(x-7)]'], '=4x-5x+x+7', { x: '2' }, [[['-7']]], [['-7', '7']]],
  [['x_{2}\\left(x_{1}+1\\right)'], '=x_1x_2-x_2', { 'x_{2}': '2', 'x_{1}': '3' }, [[['8']]], [['8', '4']]],
  [['g[t+1]-\\omega\\,t'], '=gt-g-\\omega\\,t', { g: '2', t: '3', '\\omega': '5' }, [[['-7']]], [['-7', '-11']]],
  [['\\left|\\left|x-9\\right|+1\\right|'], '=x', { x: '2' }, [[['8']]], [['8', '2']]],
  [['[x+1]+\\sqrt[3]{8}'], '=x+2', { x: '2' }, [[['5']]], [['5', '4']]],
  [['\\begin{cases}x+y=3\\\\x-y=1\\end{cases}'], 'x=1', { x: '2', y: '1' }, [[['3', '3'], ['1', '1']]], [['2', '1']]],
  [['x+y=3', 'x-y=1'], '2x=5', { x: '2', y: '1' }, [[['3', '3']], [['1', '1']]], [['4', '5']]],
  [['x^{2}=2'], 'x=2', { x: '-\\sqrt{2}' }, [[['2', '2']]], [['-\\sqrt{2}', '2']]],
  [['x^{2}=9'], 'x=\\pm2', { x: '3' }, [[['9', '9']]], [['3', '2'], ['3', '-2']]],
  [['a(b+c)'], '=ab+c', { a: '2', b: '1', c: '1' }, [[['4']]], [['4', '3']]],
  [['f(x)=(x+1)^{2}'], '=x^{2}+1', { x: '1', 'f(x)': '4' }, [[['4', '4']]], [['4', '2']]],
  [['y=2(x+3)'], '=2x+5', { x: '1', y: '8' }, [[['8', '8']]], [['8', '7']]],
  [['y=2x+3'], 'x=\\frac{y+3}{2}', { x: '0', y: '3' }, [[['3', '3']]], [['0', '3']]],
];
for (const [from, to, ...rest] of realSlips) {
  test(`confirms a real slip: ${from.join(' and ')} then ${to}`, () => assert.equal(replay(from, to, ...rest), ''));
}

test('numbers that break a condition prove nothing', () => {
  const hint = structuredClone(hints[0]);
  hint.step.assuming = ['x\\ne8'];
  assert.match(proofProblems(hint).join('\n'), /condition x\\ne8 is false/);
  hint.step.assuming = ['x\\ne1', 'x>0'];
  assert.deepEqual(proofProblems(hint), []);
});

// Correct work, or work we can't judge. No numbers may turn any of these into a slip.
const notSlips = [
  ['a second case covers it', ['x^{2}=4'], 'x=2', { x: '-2' }, [[['4', '4']]], [['-2', '2']], /covers these/, { beside: [['x=-2'], [[['-2', '-2']]]] }],
  ['an extra root was dropped', ['(x-2)(x+1)=0'], 'x=2', { x: '-1' }, [[['0', '0']]], [['-1', '2']], /is false/, { earlier: [['\\sqrt{x+2}=x'], [[['1', '-1']]]] }],
  ['plus or minus is right', ['x^{2}=4'], 'x=\\pm2', { x: '2' }, [[['4', '4']]], [['2', '2'], ['2', '-2']], /is true/],
  ['an expression is set to zero', ['x^{2}-4'], 'x^{2}-4=0', { x: '3' }, [[['5']]], [['5', '0']], /does not continue/],
  ['numbers are put into an expression', ['x=2'], 'x^{2}+1', { x: '2' }, [[['2', '2']]], [['5']], /bare/],
  ['an equation is loosely continued', ['2x+6=10'], '=2x', { x: '2' }, [[['10', '10']]], [['10', '4']], /not a definition/],
  ['an inequality is loosely continued', ['x<5'], '=3', { x: '2' }, [[['2', '5']]], [['5', '3']], /not a definition/],
  ['a new variable appears', ['2x+6=10'], 'y=x+1', { x: '2', y: '0' }, [[['10', '10']]], [['0', '3']], /new variable/],
  ['an intercept is found', ['y=2x+3'], 'x=0', { x: '1', y: '5' }, [[['5', '5']]], [['1', '0']], /loses y/],
  ['a critical point is found', ['y=x^{2}-4x'], '2x-4=0', { x: '1', y: '-3' }, [[['-3', '-3']]], [['-2', '0']], /loses y/],
  ['a number is put in for x', ['x^{2}+1'], '=2^{2}+1', { x: '1' }, [[['2']]], [['2', '5']], /loses x/],
  ['an inverse is set up', ['y=2x+3'], 'x=2y+3', { x: '1', y: '5' }, [[['5', '5']]], [['1', '13']], /swaps/],
  ['a derivative is taken', ['y=x^{2}'], '\\frac{dy}{dx}=2x', { x: '1', y: '1' }, [[['1', '1']]], [['0', '2']], /unsure for now/],
  ['the numbers are rounded', ['x^{5}-x-1=0'], 'x=1', { x: '1.1673039782614187' }, [[['0', '0']]], [['1.1673039782614187', '1']], /exact/],
  ['the numbers are only nearly right', ['x^{2}=0'], 'x=0', { x: '\\frac{1}{100000}' }, [[['0', '0']]], [['\\frac{1}{100000}', '0']], /is false/],
];
for (const [what, from, to, values, fromWorked, toWorked, complaint, more] of notSlips) {
  test(`never a slip when ${what}`, () => assert.match(replay(from, to, values, fromWorked, toWorked, more), complaint));
}
