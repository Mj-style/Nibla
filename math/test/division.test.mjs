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

// A condition on another letter must be needed. Each was checked by putting numbers in for the letters.
const conditions = [
  // A letter in front of x in a repeated bottom. With k = 0 these are just x = 0, x = 1 and x = 2.
  ['\\frac{x}{(kx+1)^{2}}=0', 'x=0', []],
  ['\\frac{x-1}{(kx+1)^{2}}=0', 'x=1', ['k+1\\ne0']],
  ['\\frac{x-2}{(ax-1)^{2}}=0', 'x=2', ['2a-1\\ne0']],
  ['\\frac{x-2}{(ax-1)^{5}}=0', 'x=2', ['2a-1\\ne0']],
  ['\\frac{x}{(kx+1)^{2}(ax+1)^{3}}=0', 'x=0', []],
  ['\\frac{x-1}{(akx+1)^{2}}=0', 'x=1', ['ak+1\\ne0']],
  // In a factor that the top shares.
  ['\\frac{(ax-1)^{2}(x-2)}{ax-1}=0', 'x=2', ['2a-1\\ne0']],
  ['\\frac{(ax-1)^{3}(x-2)}{(ax-1)^{2}}=0', 'x=2', ['2a-1\\ne0']],
  ['\\frac{(ax-1)^{2}}{ax-1}=0', null, []],
  // In a bottom inside a bottom.
  ['\\frac{x}{\\frac{1}{(kx+1)^{2}}}=0', 'x=0', []],
  ['\\frac{1}{\\frac{1}{(kx+1)^{2}}}=0', null, []],
  // Here the letter does matter: with k = 0 the bottom is 0 for every x.
  ['\\frac{x}{(kx+k)^{2}}=0', 'x=0', ['k\\ne0']],
  ['\\frac{kx}{(x-1)^{2}}=0', 'x=0', ['k\\ne0']],
  // With b = 0 the bottom is 0 for every x, so there is no solution then either.
  ['\\frac{(bx+b)^{3}}{(bx+b)^{2}+(bx+b)^{4}}=0', null, []],
  ['\\frac{x^{2}+a^{2}}{x-1}=0', null, ['a\\ne0']],
  // With a and b both 0 these have the solution x=0.
  ['\\frac{x^{2}+a^{2}+b^{2}}{x-1}=0', null, ['a^{2}+b^{2}\\ne0']],
  ['\\frac{x^{2}+a^{2}+b^{2}}{x-c}=0', null, ['a^{2}+b^{2}\\ne0']],
  ['\\frac{x^{2}+a^{2}}{x-b}=0', null, ['a\\ne0']],
  ['\\frac{x^{2}+a^{2}b^{2}}{x-1}=0', null, ['ab\\ne0']],
  ['\\frac{x^{2}+(a^{2}-2)^{2}}{x-1}=0', null, ['a^{2}-2\\ne0']],
  // With a and b both 0 every x but 1 is a solution.
  ['\\frac{(a^{2}+b^{2})(x^{2}+1)}{x-1}=0', null, ['a^{2}+b^{2}\\ne0']],
  // With a = 0 the solution x=0 isn't allowed. Otherwise it stays right.
  ['\\frac{x(x^{2}+a^{2})}{x-a}=0', 'x=0', ['a\\ne0']],
  // With b = 0 there is one more solution, x=a.
  ['\\frac{x((x-a)^{2}+b^{2})}{x^{2}+1}=0', 'x=0', ['b\\ne0']],
  // x^2+1 is never 0, so what a does to it says nothing about the answer.
  ['\\frac{x^{2}+1}{x^{2}-a}=0', null, []],
  ['\\frac{(x^{2}+1)(x-2)}{x^{2}-a}=0', 'x=2', ['a-4\\ne0']],
  ['\\frac{x^{3}-a}{x^{2}+x+1}=0', 'x=\\sqrt[3]{a}', []],
  // The same condition is not repeated as a power.
  ['\\frac{x^{2}-a}{x^{2}-4}=0', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a-4\\ne0', 'a\\ge0']],
  // The number in front of x^2 is 0 when k is, and then x=-1/k has no value.
  ['\\frac{kx^{2}+x}{x-1}=0', 'x=0\\lor x=-\\frac{1}{k}', ['k+1\\ne0', 'k\\ne0']],
  // A factor in front of the whole top stays out of the other condition.
  ['\\frac{ax+a}{x^{2}+b}=0', 'x=-1', ['a\\ne0', 'b+1\\ne0']],
  // Letters in an x^2 on the top and on the bottom, also with a loose x.
  ['\\frac{x^{2}-a}{x^{2}-b}=0', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a-b\\ne0', 'a\\ge0']],
  ['\\frac{x(x^{2}-a)}{x^{2}-b}=0', 'x=0\\lor x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['ab-b^{2}\\ne0', 'a\\ge0']],
  // (x-a)^2+1 is never 0, so only x=0 has to stay off the bottom.
  ['\\frac{x((x-a)^{2}+1)}{x^{2}+b}=0', 'x=0', ['b\\ne0']],
  // These can never be 0, so there is nothing to ask.
  ['\\frac{(a^{2}+b^{2}+1)x^{2}+1}{x-1}=0', null, []],
  ['\\frac{(a^{2}-a+1)(x^{2}+1)}{x-a}=0', null, []],
  ['\\frac{(a^{2}+1)(a-3)(x^{2}+1)}{x-2}=0', null, ['a-3\\ne0']],
  ['\\frac{((a-b)^{2}+1)(x^{2}+1)}{x-a}=0', null, []],
  ['\\frac{x-a}{(bx+2)^{2}+1}=0', 'x=a', []],
  // With a at least 0, a+1 and a+b^2+1 can't be 0.
  ['\\frac{x^{2}-a}{x^{2}+1}=0', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a\\ge0']],
  ['\\frac{x^{2}-a}{x^{2}+b^{2}+1}=0', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a\\ge0']],
  // Dividing by a letter alone. With k = 0 these have no meaning, so no solution either.
  ['\\frac{1}{k}\\cdot\\frac{1}{x-1}=0', null, []],
  ['\\frac{\\frac{1}{x}}{k}=0', null, []],
  ['\\frac{1}{k}+\\frac{1}{x}=\\frac{1}{k}', null, []],
  ['\\frac{1}{k}\\cdot\\frac{x^{2}+1}{x}=0', null, []],
  ['\\frac{1}{k^{2}(k-1)}\\cdot\\frac{x^{2}+1}{x}=0', null, []],
  ['\\frac{1}{a^{2}+b^{2}}\\cdot\\frac{x^{2}+1}{x}=0', null, []],
  // Here k = 0 takes the solution away, so it has to be said.
  ['\\frac{1}{k}\\cdot\\frac{x-2}{x-1}=0', 'x=2', ['k\\ne0']],
  ['\\frac{1}{a^{2}+b^{2}}\\cdot\\frac{x-2}{x-1}=0', 'x=2', ['a^{2}+b^{2}\\ne0']],
  ['\\frac{1}{k^{2}+1}\\cdot\\frac{x-2}{x-1}=0', 'x=2', []],
  ['\\frac{1}{k}\\cdot\\frac{x}{x}=\\frac{1}{k}', null, ['k\\ne0', 'x\\ne0']],
  ['\\frac{1}{k^{2}+1}\\cdot\\frac{x}{x}=\\frac{1}{k^{2}+1}', null, ['x\\ne0']],
  // Each condition once, also when two places ask for it.
  ['\\frac{1}{k}\\cdot\\frac{x-2}{k(k-1)x}=0', 'x=2', ['k\\ne0', 'k-1\\ne0']],
  // a^2+b^2-4a-6b+13 is 0 only with a = 2 and b = 3.
  ['\\frac{1}{(a-2)^{2}+(b-3)^{2}}\\cdot\\frac{x-2}{x-1}=0', 'x=2', ['a^{2}+b^{2}-4a-6b+13\\ne0']],
  // The values where these are 0 can't be written exactly, but there the answer surely makes the bottom 0.
  ['\\frac{bx+3}{x(x^{2}-2x+b)}=0', 'x=-\\frac{3}{b}', ['b^{3}+6b+9\\ne0', 'b\\ne0']],
  ['\\frac{1}{a^{3}-a-1}\\cdot\\frac{x-2}{x-1}=0', 'x=2', ['a^{3}-a-1\\ne0']],
  // a^2+b^2 is 0 only where a is, and a can't be 0 already.
  ['\\frac{ax+b}{x^{2}+1}=0', 'x=-\\frac{b}{a}', ['a\\ne0']],
  ['\\frac{x-2}{a(a^{2}+b^{2})x}=0', 'x=2', ['a\\ne0']],
  ['\\frac{1}{a(a^{2}+b^{2})}\\cdot\\frac{x}{x}=\\frac{1}{a(a^{2}+b^{2})}', null, ['a\\ne0', 'x\\ne0']],
  // a(a^2+2sqrt(2)) next to a root, where only a can be 0.
  ['\\frac{\\sqrt{2}x+a}{x^{3}-a}=0', 'x=-\\frac{\\sqrt{2}a}{2}', ['a\\ne0']],
  // Here a and b can't be 0, so it has to try numbers below 1 to make a^2+b^2 exactly 1.
  ['\\frac{(a^{2}+b^{2}-1)(ax+b)}{x}=0', 'x=-\\frac{b}{a}', ['a^{2}+b^{2}-1\\ne0', 'b\\ne0', 'a\\ne0']],
  ['\\frac{1}{k}\\cdot\\frac{1}{k^{3}}\\cdot\\frac{x-2}{x}=0', 'x=2', ['k\\ne0']],
  // (a^2+1)(a+b), where only a+b can be 0.
  ['\\frac{(ax+1)(x+b)}{x-a}=0', 'x=-\\frac{1}{a}\\lor x=-b', ['a+b\\ne0', 'a\\ne0']],
  // (a^2+2)(2a^2-1), where only the second can be 0.
  ['\\frac{(x^{2}-2)(x^{2}+a^{2})}{ax+1}=0', 'x=-\\sqrt{2}\\lor x=\\sqrt{2}', ['2a^{2}-1\\ne0', 'a\\ne0']],
  // a^4+a+1 is never 0.
  ['\\frac{(a^{4}+a+1)(x^{2}+1)}{x-1}=0', null, []],
  // A cube root also has a value below 0, so a+1 stays.
  ['\\frac{x^{3}-a}{x-a}=0', 'x=\\sqrt[3]{a}', ['a^{3}-a\\ne0']],
  ['\\frac{1}{a}\\cdot\\frac{x^{2}-a}{x^{2}+1}=0', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a\\ne0', 'a\\ge0']],
  // Two roots at once, also where one of them comes to a whole number.
  ['\\frac{(x^{2}+b)(x^{2}-2)}{x-a}=0', 'x=\\sqrt{2}\\lor x=-\\sqrt{2}\\lor x=\\sqrt{-b}\\lor x=-\\sqrt{-b}', ['a^{4}+a^{2}b-2a^{2}-2b\\ne0', 'b\\le0']],
  ['\\frac{(x^{2}-a^{2})(x^{2}+b)}{x-\\sqrt{2}}=0', 'x=a\\lor x=-a\\lor x=\\sqrt{-b}\\lor x=-\\sqrt{-b}', ['a^{2}b+2a^{2}-2b-4\\ne0', 'b\\le0']],
  // b(ab-1) next to a root.
  ['\\frac{x}{(ab-1)(ax+b)(x-\\sqrt{2})}=0', 'x=0', ['\\sqrt{2}ab^{2}-\\sqrt{2}b\\ne0']],
  // Several factors, each of them needed by itself.
  ['\\frac{(a^{2}-b^{2})(x^{2}+1)}{x-1}=0', null, ['a^{2}-b^{2}\\ne0']],
  ['\\frac{(a-1)(a+b)(x^{2}+1)}{x-1}=0', null, ['a^{2}+ab-a-b\\ne0']],
  // For the square root of -b, b can't be above 0. The numbers tried for a have to respect that.
  ['\\frac{a(x^{2}+b)}{x-1}=0', 'x=\\sqrt{-b}\\lor x=-\\sqrt{-b}', ['a\\ne0', 'b+1\\ne0', 'b\\le0']],
  // Roots next to the letters.
  ['\\frac{bx+\\sqrt{2}}{abx+\\sqrt{2}}=0', 'x=-\\frac{\\sqrt{2}}{b}', ['a-1\\ne0', 'b\\ne0']],
  ['\\frac{x-1}{(\\sqrt{2}ax-1)^{2}}=0', 'x=1', ['2a-\\sqrt{2}\\ne0']],
];
for (const [latex, answer, assuming] of conditions) {
  test(`asks only what is needed of the letters in ${latex}`, () => {
    const result = solve(latex);
    assert.equal(result.problem, undefined, JSON.stringify(result));
    assert.equal(result.latex, answer);
    assert.deepEqual([...result.assuming].sort(), [...assuming].sort());
  });
}
test('refuses when it cannot tell whether a condition is needed', () => {
  // a^3-a-1 is 0 for one real a, which can't be written exactly.
  assert.equal(solve('\\frac{x^{2}+(a^{3}-a-1)^{2}}{x-1}=0').problem, 'unsupported');
  // With a = 1 and c = 1 both are 0 for the same complex x, but for no real one.
  assert.equal(solve('\\frac{x^{3}-c}{x^{2}+ax+1}=0').problem, 'unsupported');
  // x^2+a^2 = 0 needs a to be 0, but then x is 0 as well, which isn't allowed.
  assert.equal(solve('\\frac{x^{2}+a^{2}}{x}=0').problem, 'unsupported');
  // a^4+b^4-2a^2b+2 is never 0, but it can't see that.
  assert.equal(solve('\\frac{(a^{4}+b^{4}-2a^{2}b+2)(x^{2}+1)}{x-a}=0').problem, 'unsupported');
  // Dividing out a factor with a root can leave ab+sqrt(2) in front, and that must not become a condition.
  assert.equal(solve('\\frac{(\\sqrt{2}x+a)(x-1)}{(\\sqrt{2}x+a)^{2}(bx-1)}=0').problem, 'unsupported');
});

test('refuses a condition that is never needed', () => {
  const refused = [
    // a^2+b^2 is 0 only when a and b both are. Then x=0 would be the solution, but it makes the bottom 0.
    '\\frac{x^{2}+a^{2}+b^{2}}{x-a}=0',
    '\\frac{x^{2}+a^{2}+b^{2}}{x-ab}=0',
    '\\frac{x^{2}+a^{2}+b^{2}}{x-a-b}=0',
    '\\frac{x^{2}+a^{2}+b^{2}}{ax+b}=0',
    '\\frac{x^{2}+c^{2}(a^{2}+b^{2})^{2}}{x-a}=0',
    // The same for a factor in front: with a and b both 0, the bottom is 0 for every x.
    '\\frac{(a^{2}+b^{2})(x^{2}+1)}{ax+b}=0',
    '\\frac{c(a^{2}+b^{2})(x^{2}+1)}{ax+b}=0',
    // With k = 0 this says 1 = 0, which has no solution either.
    '\\frac{k^{2}x^{2}+1}{x-1}=0',
    '\\frac{a^{2}x^{2}+b^{2}}{x-1}=0',
    // x=0 is the only solution for every k, also when k is 0.
    '\\frac{x^{3}+k^{2}x}{x-1}=0',
    '\\frac{k^{2}x^{3}+x}{x-1}=0',
    '\\frac{x^{3}+a^{2}x+b^{2}x}{x-1}=0',
    // With k = 1 the other solution would be x=1, but it makes the bottom 0. Only k = 0 matters.
    '\\frac{x((x-1)^{2}+k^{2}(k-1)^{2})}{x-k}=0',
  ];
  for (const latex of refused) {
    assert.equal(solve(latex).problem, 'unsupported', latex);
  }
});

test('refuses conditions that it cannot take apart or cannot find exact numbers for', () => {
  const refused = [
    // (a^2+b^2)(a+b^3): only the first factor may be 0 at a place it tries.
    '\\frac{x+b}{(x^{2}+a^{2})(x^{3}-a)}=0',
    // b has to be at most 0 as well, and b^3+6b^2+9b+1 is 0 at three numbers that aren't fractions.
    '\\frac{x^{2}+b}{x^{3}-3x+1}=0',
    // a^2-b and -b are both at least 0 here, and a^2-b is 0 only where a and b are.
    '\\frac{x^{2}+b}{(a^{2}-b)(x-a)}=0',
    // Next to roots it may miss a factor, such as b in b(a^2+sqrt(2)).
    '\\frac{(a^{2}b+\\sqrt{2}b)(x-a)}{x+b}=0',
    '\\frac{(ax+1)(\\sqrt{2}x+a)}{x^{2}+1}=0',
  ];
  for (const latex of refused) {
    assert.equal(solve(latex).problem, 'unsupported', latex);
  }
});
test('does not stop at numbers that make a whole condition 0', () => {
  // With b = 0, b(a+sqrt(2)) is 0 for every a. This once crashed.
  assert.deepEqual(solve('\\frac{x-b}{(a+\\sqrt{2})x}=0').assuming, ['a+\\sqrt{2}\\ne0', 'b\\ne0']);
  assert.equal(solve('\\frac{x^{2}-a^{2}}{(a+\\sqrt{2})(x-1)(x^{2}+b)}=0').problem, 'unsupported');
});

test('refuses a product of conditions when one of them may be needless', () => {
  const refused = [
    // With a and b both 0 the bottom is 0 for every x, so only a+b-1 matters.
    '\\frac{(a^{2}+b^{2})(a+b-1)(x^{2}+1)}{ax+b}=0',
    '\\frac{x^{2}+(a^{2}+b^{2})^{2}(a+b-1)^{2}}{x-a}=0',
    // The same with a = 2 and b = 3, next to a factor with another letter.
    '\\frac{c((a-2)^{2}+(b-3)^{2})(x^{2}+1)}{(a-2)x+b-3}=0',
    '\\frac{x(x^{2}+c^{2}((a-2)^{2}+(b-3)^{2})^{2})}{x-c}=0',
    // (a-1)^2+(b-1)^2 is 0 only where a-1 is, and a-1 can't be 0 already.
    '\\frac{1}{a-1}\\cdot\\frac{1}{(a-1)^{2}+(b-1)^{2}}\\cdot\\frac{x-2}{x}=0',
    '\\frac{1}{a-1}\\cdot\\frac{1}{(a-1)^{2}+(b-1)^{2}}\\cdot\\frac{x}{x}=\\frac{1}{(a-1)((a-1)^{2}+(b-1)^{2})}',
  ];
  for (const latex of refused) {
    assert.equal(solve(latex).problem, 'unsupported', latex);
  }
});

const inverse = (...rows) => `\\begin{pmatrix}${rows.join('\\\\')}\\end{pmatrix}^{-1}`;
test('refuses an unknown in an inverse matrix that also holds a root', () => {
  const column = '\\begin{pmatrix}0\\\\1\\end{pmatrix}=\\begin{pmatrix}0\\end{pmatrix}';
  const refused = [
    // This once gave x=-1, but the determinant of an inverse is never 0.
    `\\det(${inverse('x+1&\\sqrt{2}', 'x+4&x+2')})=0`,
    // This once gave no solution, but x=-sqrt(2) is one.
    `\\begin{pmatrix}0&1\\end{pmatrix}${inverse('x+\\sqrt{2}&x+1', 'x+4&x+2')}${column}`,
    `\\det(${inverse('x+1&\\sqrt[3]{2}', 'x+4&x+2')})=0`,
    `\\det(${inverse('x+1&2^{0.5}', 'x+4&x+2')})=0`,
    // The root and the unknown in different places, and another letter in the matrix instead.
    `\\det((${inverse('x&1', '1&2')}+\\begin{pmatrix}\\sqrt{2}&0\\\\0&1\\end{pmatrix})^{-2})=0`,
    `\\frac{1}{x}+\\det(${inverse('a&\\sqrt{2}', 'a+1&a')})=0`,
  ];
  for (const latex of refused) {
    assert.equal(solve(latex).problem, 'not-linear', latex);
  }
  assert.equal(solve([`\\det(${inverse('x+1&k', 'x+4&x+2')})=0`, 'k=\\sqrt{2}'], 'x').problem, 'not-linear');
});
test('still solves next to a matrix with roots that is not inverted', () => {
  const squared = '\\det(\\begin{pmatrix}a&\\sqrt{2}\\\\1&1\\end{pmatrix}^{2})';
  assert.equal(solve(`\\frac{1}{x}+${squared}=0`, 'x').latex, 'x=-\\frac{1}{a^{2}-2\\sqrt{2}a+2}');
});
test('still solves for an unknown in an inverse matrix without roots', () => {
  assert.equal(solve(`\\det(${inverse('x+1&2', 'x+4&x+2')})=0`).outcome, 'none');
  assert.equal(solve(`\\det(${inverse('x&1', '1&1')})=2`).latex, 'x=\\frac{3}{2}');
  assert.equal(solve(`\\det(${inverse('x&1', '1&1')})=\\sqrt{2}`).latex, 'x=\\frac{2+\\sqrt{2}}{2}');
});
test('a solution with a letter next to a root inside a root has no decimal', () => {
  // This once crashed, also without a division.
  for (const latex of ['\\frac{1}{bx+\\sqrt{2}}-\\frac{1}{bx+3}=2', '(bx)^{2}-2bx=\\sqrt{2}']) {
    const result = solve(latex);
    assert.equal(result.outcome, 'several', latex);
    assert.equal(result.decimal, null);
  }
});
