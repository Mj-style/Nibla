// Quadratics, cubics and other polynomial equations in one unknown.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { check } from '../src/checker/check.mjs';
import { staysFast } from './work.mjs';

const solve = (lines, variable) => calculate({ lines: [lines].flat(), asked: 'solve', variable });

// Each entry is [the equation, how many solutions, the answer, the conditions].
const solved = [
  // Quadratics.
  ['x^{2}=4', 'several', 'x=-2\\lor x=2'],
  ['x^{2}=0', 'one', 'x=0'],
  ['x^{2}=x', 'several', 'x=0\\lor x=1'],
  ['(x-1)(x-2)=0', 'several', 'x=1\\lor x=2'],
  ['x^{2}-5x+6=0', 'several', 'x=2\\lor x=3'],
  ['x^{2}+2x+1=0', 'one', 'x=-1'],
  ['0.5x^{2}=2', 'several', 'x=-2\\lor x=2'],
  ['\\frac{x^{2}}{3}=\\frac{1}{12}', 'several', 'x=-\\frac{1}{2}\\lor x=\\frac{1}{2}'],
  ['x^{2}=x+1', 'several', 'x=\\frac{1-\\sqrt{5}}{2}\\lor x=\\frac{1+\\sqrt{5}}{2}'],
  ['x^{2}+3x=2x^{2}-10', 'several', 'x=-2\\lor x=5'],
  ['4=x^{2}', 'several', 'x=-2\\lor x=2'],
  ['t^{2}=9', 'several', 't=-3\\lor t=3'],
  ['8x^{2}=1', 'several', 'x=-\\frac{\\sqrt{2}}{4}\\lor x=\\frac{\\sqrt{2}}{4}'],
  // The unknown cancels down to a linear equation, or cancels completely.
  ['x^{2}+x=x^{2}+3', 'one', 'x=3'],
  ['2x^{2}=2x^{2}', 'infinite', null],
  ['x^{2}=x^{2}+1', 'none', null],
  // No real solution.
  ['x^{2}+1=0', 'none', null],
  ['x^{2}+x+1=0', 'none', null],
  ['x^{4}+4=0', 'none', null],
  ['(x^{2}+1)(x^{2}+x+1)=0', 'none', null],
  // Roots and pi among the numbers.
  ['\\pi x^{2}=4\\pi', 'several', 'x=-2\\lor x=2'],
  ['x^{2}=3+2\\sqrt{2}', 'several', 'x=-1-\\sqrt{2}\\lor x=1+\\sqrt{2}'],
  ['x^{2}=1+\\sqrt{2}', 'several', 'x=-\\sqrt{1+\\sqrt{2}}\\lor x=\\sqrt{1+\\sqrt{2}}'],
  ['x^{2}=1-\\sqrt{2}', 'none', null],
  ['x^{2}-2\\sqrt{2}x+2=0', 'one', 'x=\\sqrt{2}'],
  // Cubics.
  ['x^{3}=8', 'one', 'x=2'],
  ['x^{3}=-8', 'one', 'x=-2'],
  ['x^{3}=2', 'one', 'x=\\sqrt[3]{2}'],
  ['x^{3}=x', 'several', 'x=-1\\lor x=0\\lor x=1'],
  ['(x-2)^{3}=0', 'one', 'x=2'],
  ['(x-1)^{2}(x+3)=0', 'several', 'x=-3\\lor x=1'],
  ['(x-1)^{3}=2', 'one', 'x=1+\\sqrt[3]{2}'],
  ['6x^{3}-11x^{2}+6x-1=0', 'several', 'x=\\frac{1}{3}\\lor x=\\frac{1}{2}\\lor x=1'],
  ['x^{3}-x^{2}-2x+2=0', 'several', 'x=-\\sqrt{2}\\lor x=1\\lor x=\\sqrt{2}'],
  ['x^{3}-6x-6=0', 'one', 'x=\\sqrt[3]{2}+\\sqrt[3]{4}'],
  ['x^{3}-1=0', 'one', 'x=1'],
  // Cubics without a simple exact form.
  ['x^{3}-3x+1=0', 'several', 'x\\approx-1.879385242\\lor x\\approx0.3472963553\\lor x\\approx1.532088886'],
  ['x^{3}+x=1', 'one', 'x\\approx0.6823278038'],
  ['(x-1)(x^{3}+x-1)=0', 'several', 'x\\approx0.6823278038\\lor x=1'],
  // Higher powers.
  ['x^{4}-5x^{2}+4=0', 'several', 'x=-2\\lor x=-1\\lor x=1\\lor x=2'],
  ['x^{4}=x^{2}', 'several', 'x=-1\\lor x=0\\lor x=1'],
  ['x^{4}-2x^{2}-1=0', 'several', 'x=-\\sqrt{1+\\sqrt{2}}\\lor x=\\sqrt{1+\\sqrt{2}}'],
  ['(x^{2}-2)(x^{2}+x+1)=0', 'several', 'x=-\\sqrt{2}\\lor x=\\sqrt{2}'],
  ['(x^{2}+x+1)(x^{3}-2)=0', 'one', 'x=\\sqrt[3]{2}'],
  ['(x-1)^{4}=5', 'several', 'x=1-\\sqrt[4]{5}\\lor x=1+\\sqrt[4]{5}'],
  ['x^{5}=32', 'one', 'x=2'],
  ['x^{100}=1', 'several', 'x=-1\\lor x=1'],
  ['x^{200}=1', 'several', 'x=-1\\lor x=1'],
  ['x^{4}-10x^{2}+1=0', 'several', 'x=-\\sqrt{2}-\\sqrt{3}\\lor x=\\sqrt{2}-\\sqrt{3}\\lor x=\\sqrt{3}-\\sqrt{2}\\lor x=\\sqrt{2}+\\sqrt{3}'],
  // Other letters stand for fixed numbers.
  ['ax^{2}+bx+c=0', 'several', 'x=\\frac{-b+\\sqrt{b^{2}-4ac}}{2a}\\lor x=\\frac{-b-\\sqrt{b^{2}-4ac}}{2a}', ['a\\ne0', 'b^{2}-4ac\\ge0']],
  ['x^{2}=a', 'several', 'x=\\sqrt{a}\\lor x=-\\sqrt{a}', ['a\\ge0']],
  ['x^{2}+a=0', 'several', 'x=\\sqrt{-a}\\lor x=-\\sqrt{-a}', ['a\\le0']],
  ['x^{2}=a^{2}', 'several', 'x=a\\lor x=-a', []],
  ['(x-a)(x-b)=0', 'several', 'x=a\\lor x=b', []],
  ['ax^{2}=0', 'one', 'x=0', ['a\\ne0']],
  ['ax^{2}=a', 'several', 'x=-1\\lor x=1', ['a\\ne0']],
  ['ax^{2}+bx=0', 'several', 'x=0\\lor x=-\\frac{b}{a}', ['a\\ne0']],
  ['x^{2}+2bx+c=0', 'several', 'x=-b+\\sqrt{b^{2}-c}\\lor x=-b-\\sqrt{b^{2}-c}', ['b^{2}-c\\ge0']],
  ['x^{2}+a^{2}=0', 'none', null, ['a\\ne0']],
  ['x^{2}+a^{2}+1=0', 'none', null, []],
  ['x^{3}=a', 'one', 'x=\\sqrt[3]{a}', []],
  ['x^{2}=a^{2}+1', 'several', 'x=\\sqrt{a^{2}+1}\\lor x=-\\sqrt{a^{2}+1}', []],
];
for (const [latex, outcome, answer, assuming = []] of solved) {
  test(`solves ${latex}`, () => {
    const result = solve(latex);
    assert.deepEqual([result.outcome, result.latex, result.assuming], [outcome, answer, assuming], JSON.stringify(result));
  });
}

test('the whole answer has the shape that linear answers have', () => {
  assert.deepEqual(solve('x^{2}=4'), { outcome: 'several', latex: 'x=-2\\lor x=2', decimal: null, free: [], unknowns: ['x'], assuming: [] });
  assert.deepEqual(solve('2x^{2}=2x^{2}').free, ['x']);
});
test('says when only real solutions are missing', () => {
  assert.equal(solve('x^{2}+1=0').reason, 'not-real');
  // This one has no solution of any kind.
  assert.equal(solve('x^{2}=x^{2}+1').reason, undefined);
});
test('gives decimals of exact solutions', () => {
  assert.equal(solve('x^{2}=\\frac{1}{4}').decimal, 'x=-0.5\\lor x=0.5');
  assert.equal(solve('x^{2}=2').decimal, 'x\\approx-1.414213562\\lor x\\approx1.414213562');
  assert.equal(solve('x^{2}=1+\\sqrt{2}').decimal, 'x\\approx-1.553773974\\lor x\\approx1.553773974');
  assert.equal(solve('ax^{2}+bx+c=0').decimal, null);
  assert.equal(solve('x^{3}+x=1').decimal, null);
});
test('solves for the letter that was asked for', () => {
  assert.equal(solve('A=\\pi r^{2}', 'r').latex, 'r=\\frac{\\sqrt{\\pi A}}{\\pi}\\lor r=-\\frac{\\sqrt{\\pi A}}{\\pi}');
  assert.deepEqual(solve('A=\\pi r^{2}', 'r').assuming, ['A\\ge0']);
  assert.equal(solve('x^{2}+y^{2}=1', 'x').latex, 'x=\\sqrt{1-y^{2}}\\lor x=-\\sqrt{1-y^{2}}');
  assert.equal(solve('x^{2}+y^{2}=1').problem, 'not-linear');
});
test('uses a letter that another line gives a number', () => {
  assert.equal(solve(['x^{2}=k', 'k=9']).latex, 'x=-3\\lor x=3');
  assert.equal(solve(['ax^{2}+bx+c=0', 'a=1', 'b=-3', 'c=2']).latex, 'x=1\\lor x=2');
});

const refused = [
  ['x^{5}-x-1=0', 'unsupported'],
  ['x^{5}-5x+1=0', 'unsupported'],
  ['x^{4}+x=1', 'unsupported'],
  ['ax^{3}+bx^{2}+cx+d=0', 'unsupported'],
  ['x^{4}+ax^{2}+b=0', 'unsupported'],
  // The unknown is under a division, so an answer could be a number that isn't allowed.
  ['\\frac{x^{2}-1}{x-1}=2', 'not-linear'],
  ['\\frac{x^{2}}{x}=0', 'not-linear'],
  ['x+\\frac{1}{x}=2', 'not-linear'],
  ['x^{2}+x^{0}=1', 'not-linear'],
  ['x^{2}<4', 'unsupported'],
];
for (const [latex, problem] of refused) {
  test(`refuses ${latex}`, () => assert.equal(solve(latex).problem, problem));
}
test('refuses systems with powers', () => {
  assert.equal(solve(['x^{2}+y=1', 'x+y=1']).problem, 'not-linear');
  assert.equal(solve(['x^{2}=4', 'x^{2}+x=6']).problem, 'not-linear');
});

test('very large numbers stay exact, and stay fast', () => {
  const huge = `1${'0'.repeat(60)}`;
  staysFast(() => {
    assert.equal(solve(`x^{2}=${huge}`).latex, `x=-1${'0'.repeat(30)}\\lor x=1${'0'.repeat(30)}`);
  }, { calls: 3500, steps: 210, seconds: 1 });
  staysFast(() => {
    assert.equal(solve(`(x-${huge})(x-3)(x+7)=0`).latex, `x=-7\\lor x=3\\lor x=${huge}`);
  }, { calls: 34000, steps: 9600, seconds: 1 });
  // The number under the root is too long to take apart completely, but the answer is still exact.
  staysFast(() => {
    assert.equal(solve('x^{2}+123456789x+1=0').latex, 'x=\\frac{-123456789-31\\sqrt{15860123569397}}{2}\\lor x=\\frac{-123456789+31\\sqrt{15860123569397}}{2}');
  }, { calls: 112000, steps: 5800, seconds: 1 });
});
test('a very small solution next to a very large one comes first, with its decimal', () => {
  const cases = [
    ['x^{2}-100000000000000000000x+1=0', 'x\\approx1\\cdot10^{-20}\\lor x\\approx1\\cdot10^{20}'],
    ['900x^{2}-45000000000000000000000000x+90000000=0', 'x\\approx2\\cdot10^{-18}\\lor x\\approx5\\cdot10^{22}'],
    ['x^{2}+100000000000000000000x+1=0', 'x\\approx-1\\cdot10^{20}\\lor x\\approx-1\\cdot10^{-20}'],
    [`x^{2}-${10n ** 60n}\\pi x+1=0`, 'x\\approx3.183098862\\cdot10^{-61}\\lor x\\approx3.141592654\\cdot10^{60}'],
    // The fourth roots nearly cancel too: (x-10^20)^4 = 10^80-1.
    [`(x-${10n ** 20n})^{4}=${10n ** 80n - 1n}`, 'x\\approx2.5\\cdot10^{-61}\\lor x\\approx2\\cdot10^{20}'],
  ];
  for (const [latex, decimal] of cases) {
    const result = solve(latex);
    assert.equal(result.decimal, decimal, latex);
    // The exact answers come in the same order.
    assert.match(result.latex, latex.startsWith('(') ? /-\\sqrt.*\+\\sqrt/ : /-[^+]*\\sqrt.*\+[^+]*\\sqrt/);
  }
});
test('different solutions never look the same', () => {
  const close = solve('8t^{3}-72t^{2}+196t-161.9999999999999999999998=4t-2');
  const shown = close.latex.split('\\lor ');
  assert.equal(shown.length, 3);
  assert.equal(new Set(shown).size, 3, close.latex);
  // Solutions that are far from the others keep ten digits.
  assert.equal(shown[2], 't\\approx5');

  // The same goes for the decimals of exact solutions.
  const exact = solve(`(x-1)^{2}=\\frac{2}{${10n ** 30n}}`);
  assert.equal(exact.decimal, 'x\\approx0.999999999999999\\lor x\\approx1');
  // And for an exact solution next to a rounded one.
  const mixed = solve(`(x-2)((x-2)^{3}-3(x-2)+\\frac{1}{${10n ** 14n}})=0`);
  assert.equal(new Set(mixed.latex.split('\\lor ').map((part) => part.replace(/x(?:=|\\approx)/, ''))).size, 4, mixed.latex);
  assert.match(mixed.latex, /x=2\\lor x\\approx2\.0000/);
});
test('solutions that 40 digits can not tell apart are not shown as decimals', () => {
  const exact = solve(`(x-1)^{2}=\\frac{2}{${10n ** 100n}}`);
  assert.equal(exact.outcome, 'several');
  assert.equal(exact.decimal, null);
  // Here the decimals are the whole answer, so there is none.
  assert.equal(solve(`x^{3}-3x+2=\\frac{1}{${10n ** 100n}}`).problem, 'too-big');
});

// Each entry is [the math, how many functions it usually runs, how many steps it usually spends,
// and the most seconds of processor time it may take].
const hostile = [
  ['(x+1)^{90}=x', 900000, 104000, 1],
  [`x^{3}+${'9'.repeat(3000)}x=1`, 4000, 250000, 1],
  [`x^{2}+${'7'.repeat(5000)}x=1`, 17, 0, 1],
  ['(x-1)(x-2)(x-3)(x-4)(x-5)(x-6)(x-7)(x-8)(x-9)(x-10)(x-11)(x-12)=1', 103000, 19000, 1],
  ['x^{99}+x^{98}+x+1=0', 960000, 250000, 1],
  ['(a+b+c+d)^{9}x^{2}+(a-b)^{9}x+c=0', 3050000, 250000, 1.5],
  ['(x^{3}+x+1)(x^{3}+x+3)(x^{3}+x+5)(x^{3}+x+7)=0', 20000, 3800, 1],
];
for (const [latex, calls, steps, seconds] of hostile) {
  test(`stays fast on ${latex.slice(0, 40)}`, () => staysFast(() => solve(latex), { calls, steps, seconds }));
}

// The shared format's own checks need `npm ci` in ../formats.
const installed = existsSync(new URL('../../formats/node_modules/ajv', import.meta.url));
if (!installed && process.env.CI) throw new Error('run npm ci in formats/ first');
test('answers can be saved as lines, and the step checker finds no slip in them', { skip: !installed }, async () => {
  const { pageProblems } = await import('../../formats/validate.mjs');
  const { readLine } = await import('../../formats/latex.mjs');
  const example = JSON.parse(readFileSync(new URL('../../formats/examples/typed-slip.json', import.meta.url), 'utf8'));
  let id = 0;
  const newId = () => `10000000-0000-4000-8000-${String(++id).padStart(12, '0')}`;
  for (const [latex, outcome, answer] of solved) {
    if (answer === null) continue;
    const { assuming } = solve(latex);
    const typed = { ...example.lines[0], id: newId(), reading: { latex } };
    const calculated = { ...example.lines[2], id: newId(), reading: { latex: answer }, follows: [{ line: typed.id }] };
    if (assuming.length) calculated.assuming = assuming;
    const lines = [typed, calculated];
    const items = lines.map((line) => ({ kind: 'line', line: line.id }));
    assert.deepEqual(pageProblems({ ...example, items, lines, hints: [] }), [], latex);
    if (outcome === 'several') assert.ok(readLine(answer).relations.length > 1);

    const quotes = lines.map((line) => ({ line: line.id, latex: line.reading.latex }));
    const step = { from: [quotes[0]], to: quotes[1], ...(assuming.length && { assuming }) };
    assert.notEqual(check(step, { newId }).verdict, 'slip', latex);
  }
});
