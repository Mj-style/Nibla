// Equations with the unknown under a division: multiply out, solve, and drop what makes a bottom zero.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { calculate } from '../src/calculate.mjs';
import { staysFast } from './work.mjs';

const solve = (lines, variable) => calculate({ lines: [lines].flat(), asked: 'solve', variable });

// Each entry is [the equation, how many solutions, the answer, the conditions].
const solved = [
  ['\\frac{2}{x}=4', 'one', 'x=\\frac{1}{2}', []],
  ['\\frac{1}{x-1}=x', 'several', 'x=\\frac{1-\\sqrt{5}}{2}\\lor x=\\frac{1+\\sqrt{5}}{2}', []],
  ['x+\\frac{1}{x}=2', 'one', 'x=1', []],
  ['2x^{-1}=4', 'one', 'x=\\frac{1}{2}', []],
  // Every root is forbidden.
  ['\\frac{x^{2}-1}{x-1}=2', 'none', null, []],
  ['\\frac{x^{2}}{x}=0', 'none', null, []],
  ['x^{2}+x^{0}=1', 'none', null, []],
  ['\\frac{x}{x-2}=\\frac{2}{x-2}', 'none', null, []],
  ['\\frac{1}{x}=0', 'none', null, []],
  // One root of two is forbidden, also when the bottom that forbids it has cancelled.
  ['\\frac{x^{2}-3x+2}{x-1}=0', 'one', 'x=2', []],
  ['(x-3)\\frac{x-1}{x-1}(x-1)=0', 'one', 'x=3', []],
  ['\\frac{(x-1)^{3}(x-2)}{x-1}=0', 'one', 'x=2', []],
  ['\\frac{1}{\\frac{1}{x}}=0', 'none', null, []],
  ['0\\cdot\\frac{1}{x-1}+x^{2}=1', 'one', 'x=-1', []],
  ['\\frac{x^{2}-2}{x-\\sqrt{2}}=0', 'one', 'x=-\\sqrt{2}', []],
  ['\\frac{x^{4}-4}{x^{2}-2}=0', 'none', null, []],
  // x cancels completely.
  ['\\frac{x}{x}=1', 'infinite', null, ['x\\ne0']],
  ['\\frac{x^{2}-1}{x-1}=x+1', 'infinite', null, ['x-1\\ne0']],
  ['\\frac{x}{x}=2', 'none', null, []],
  // Other letters.
  ['\\frac{a}{x}=2', 'one', 'x=\\frac{a}{2}', ['a\\ne0']],
  ['\\frac{1}{x-a}=2', 'one', 'x=a+\\frac{1}{2}', []],
  ['\\frac{x-a}{x-1}=0', 'one', 'x=a', ['a-1\\ne0']],
  ['\\frac{(x-1)(x-a)}{x-1}=0', 'one', 'x=a', ['a-1\\ne0']],
  ['\\frac{1}{x}=a', 'one', 'x=\\frac{1}{a}', ['a\\ne0']],
  ['\\frac{ax}{x}=0', 'depends'],
  ['\\frac{a}{x}=0', 'depends'],
  ['\\frac{x}{x}=a', 'depends'],
];
for (const [latex, outcome, answer, assuming] of solved) {
  test(`solves ${latex}`, () => {
    const result = solve(latex);
    if (outcome === 'depends') {
      assert.equal(result.problem, 'depends');
      return;
    }
    assert.equal(result.outcome, outcome, JSON.stringify(result));
    assert.equal(result.latex, answer);
    assert.deepEqual(result.assuming, assuming);
  });
}

test('a letter in the bottom gets a condition, for two roots too', () => {
  const result = solve('\\frac{x^{2}-a}{x-1}=0');
  assert.equal(result.latex, 'x=\\sqrt{a}\\lor x=-\\sqrt{a}');
  assert.deepEqual([...result.assuming].sort(), ['a-1\\ne0', 'a\\ge0']);
});
test('a letter in a bottom that cancels still gets its condition', () => {
  const result = solve('\\frac{(ax-1)(x-2)}{ax-1}=0');
  assert.equal(result.latex, 'x=2');
  // Not a: with a = 0 the equation is just x-2 = 0.
  assert.deepEqual(result.assuming, ['2a-1\\ne0']);
});
test('uses a letter that another line gives a number', () => {
  assert.equal(solve(['\\frac{k}{x}=2', 'k=6']).latex, 'x=3');
  assert.equal(solve(['\\frac{x-k}{x-3}=0', 'k=3']).outcome, 'none');
});
test('a rounded solution never looks like a forbidden value', () => {
  const near = solve('\\frac{1}{x-1}=10^{20}');
  assert.equal(near.latex, 'x=\\frac{100000000000000000001}{100000000000000000000}');
  // Ten digits would show 1, which is exactly the value that isn't allowed.
  assert.equal(near.decimal, 'x\\approx1.00000000000000000001');
});
test('still refuses what it cannot do', () => {
  assert.equal(solve(['\\frac{2}{x}=4', '\\frac{3}{x}=6']).problem, 'not-linear');
  assert.equal(solve(['\\frac{x}{x}+y=2']).problem, 'not-linear');
  assert.equal(solve('\\frac{1}{x^{5}}=x+1').problem, 'unsupported');
});
test('huge powers under a division are stopped, and ordinary ones stay fast', () => {
  assert.equal(solve('\\frac{1}{x^{100000}-1}=x^{99999}').problem, 'too-big');
  staysFast(() => {
    assert.equal(solve('\\frac{1}{x-1}+\\frac{1}{x+1}=\\frac{1}{x}').outcome, 'none');
  }, { calls: 100000, steps: 100000, seconds: 1 });
});
test('a repeated factor gives a short condition', () => {
  assert.deepEqual(solve('\\frac{(x+a)^{20}}{x-b}=0').assuming, ['a+b\\ne0']);
  assert.deepEqual(solve('\\frac{1}{x-a}+\\frac{1}{x-b}=0').assuming, ['a-b\\ne0']);
});
