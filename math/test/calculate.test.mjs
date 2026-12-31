import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { attempt } from '../src/attempt.mjs';
import { evaluate } from '../src/evaluate.mjs';
import { read } from '../src/read.mjs';
import { equal, fromNumber, isZero } from '../src/value.mjs';
import { staysFast } from './work.mjs';

const simplify = (latex) => calculate({ lines: [latex], asked: 'simplify' });
const solve = (lines, variable) => calculate({ lines: [lines].flat(), asked: 'solve', variable });

/** Checks a list of [what is written, answer, decimal]. */
function answers(title, cases) {
  for (const [latex, answer, decimal = null] of cases) {
    test(`${title}: ${latex}`, () => {
      const result = simplify(latex);
      assert.deepEqual([result.latex, result.decimal], [answer, decimal]);
    });
  }
}

answers('exact', [
  ['\\frac{1}{4}+\\frac{1}{8}', '=\\frac{3}{8}', '=0.375'],
  ['0.1+0.2', '=\\frac{3}{10}', '=0.3'],
  ['\\frac{1}{3}+0.5', '=\\frac{5}{6}', '\\approx0.8333333333'],
  ['2^{-3}', '=\\frac{1}{8}', '=0.125'],
  ['2+3=', '=5'],
  ['2^{100}', '=1267650600228229401496703205376'],
  ['-\\frac{6}{4}', '=-\\frac{3}{2}', '=-1.5'],
]);
answers('order of operations', [
  ['-2^{2}', '=-4'],
  ['(-2)^{2}', '=4'],
  ['2+3\\cdot4', '=14'],
  ['12\\div3\\cdot2', '=8'],
  ['1/3/2', '=\\frac{1}{6}', '\\approx0.1666666667'],
  ['3--2', '=5'],
  ['3\\cdot-2', '=-6'],
  ['2|3-5|', '=4'],
  ['\\left|-3\\right|\\left|2\\right|', '=6'],
  ['5!-1', '=119'],
  ['\\frac12', '=\\frac{1}{2}', '=0.5'],
]);
answers('roots', [
  ['\\sqrt{8}+\\sqrt{2}', '=3\\sqrt{2}', '\\approx4.242640687'],
  ['\\sqrt{2}\\sqrt{3}', '=\\sqrt{6}', '\\approx2.449489743'],
  ['\\frac{1}{\\sqrt{2}}', '=\\frac{\\sqrt{2}}{2}', '\\approx0.7071067812'],
  ['\\frac{1}{1+\\sqrt{2}}', '=\\sqrt{2}-1', '\\approx0.4142135624'],
  ['(1+\\sqrt{2})(1-\\sqrt{2})', '=-1'],
  ['\\sqrt[3]{-8}', '=-2'],
  ['8^{\\frac{2}{3}}', '=4'],
  ['\\sqrt[3]{54}', '=3\\sqrt[3]{2}', '\\approx3.77976315'],
  ['\\sqrt{2}\\cdot\\sqrt[3]{2}', '=\\sqrt[6]{32}', '\\approx1.781797436'],
  ['\\frac{1}{1+\\sqrt[3]{2}}-\\frac{1}{1+\\sqrt[3]{2}}', '=0'],
  ['|1-\\sqrt{2}|', '=\\sqrt{2}-1', '\\approx0.4142135624'],
  ['\\sqrt{10^{60}}', `=1${'0'.repeat(30)}`],
]);
answers('pi and e', [
  ['\\frac{\\pi}{4}+\\frac{\\pi}{4}', '=\\frac{\\pi}{2}', '\\approx1.570796327'],
  ['\\sqrt{4\\pi}', '=2\\sqrt{\\pi}', '\\approx3.544907702'],
  ['e^{-2}', '=\\frac{1}{e^{2}}', '\\approx0.1353352832'],
]);
answers('letters', [
  ['a(b+c)', '=ab+ac'],
  ['2x+3x', '=5x'],
  ['x_1+x_{1}', '=2x_{1}'],
  ['\\pi r^{2}', '=\\pi r^{2}'],
  ['3-2y', '=3-2y'],
]);
answers('rounding', [
  ['\\frac{2}{3}', '=\\frac{2}{3}', '\\approx0.6666666667'],
  ['\\frac{99999999999}{7}\\cdot7+\\frac{1}{3}', '=\\frac{299999999998}{3}', '\\approx100000000000'],
  ['\\frac{1}{3\\cdot2^{40}}', '=\\frac{1}{3298534883328}', '\\approx3.031649006\\cdot10^{-13}'],
  ['\\frac{1}{30}', '=\\frac{1}{30}', '\\approx0.03333333333'],
]);

test('says what an answer takes for granted', () => {
  assert.deepEqual(simplify('\\frac{x^{2}-1}{x-1}'), { latex: '=x+1', decimal: null, assuming: ['x-1\\ne0'] });
  assert.deepEqual(simplify('\\frac{x}{2}').assuming, []);
});

const refused = [
  ['ambiguous', '6/2(1+2)', [0, 4]],
  ['ambiguous', '1/2x'],
  ['ambiguous', '2\\frac{1}{2}'],
  ['ambiguous', 'x^10', [2, 4]],
  ['ambiguous', '12 345'],
  ['ambiguous', 'x2'],
  ['ambiguous', '2^{3}!'],
  ['ambiguous', 'f(x)', [0, 2]],
  ['ambiguous', '2xcos(x)', [2, 5]],
  ['unreadable', ''],
  ['unreadable', '2+', [2, 2]],
  ['unreadable', '='],
  ['unreadable', '(3'],
  ['unreadable', '3)'],
  ['unreadable', '\\frac{1}{}'],
  ['unreadable', '1.2.3', undefined, 'ambiguous'],
  ['undefined', '2+\\frac{1}{3-3}', [2, 15]],
  ['undefined', '0^{0}'],
  ['undefined', '(-1)!'],
  ['not-real', '\\sqrt{1-\\sqrt{2}}'],
  ['too-big', '9^{9^{9}}'],
  ['too-big', '('.repeat(2000)],
  ['too-big', '(a+b+c+d+x+y+z+w)^{60}'],
  ['unsupported', 'x=\\pm2'],
  ['unsupported', 'i^{2}'],
  ['unsupported', '\\vec{a}\\times\\vec{b}'],
  ['unsupported', '1,234'],
  ['unsupported', '3\\%'],
  ['not-an-expression', 'x=2'],
];
for (const [problem, latex, at, instead] of refused) {
  test(`refuses ${latex.slice(0, 40)} as ${instead ?? problem}`, () => {
    const result = simplify(latex);
    assert.equal(result.problem, instead ?? problem);
    if (at) assert.deepEqual(result.at, at);
  });
}

test('solves one equation', () => {
  assert.deepEqual(solve('2x+6=10'), { outcome: 'one', latex: 'x=2', decimal: null, free: [], unknowns: ['x'], assuming: [] });
  assert.equal(solve('x^{2}+x=x^{2}+3').latex, 'x=3');
  assert.equal(solve('3x=1').decimal, 'x\\approx0.3333333333');
});
test('solves a system on separate lines or in one block', () => {
  const answer = '\\begin{cases}x=2\\\\y=1\\end{cases}';
  assert.equal(solve(['x+y=3', 'x-y=1']).latex, answer);
  assert.equal(solve('\\begin{cases}x+y=3\\\\x-y=1\\end{cases}').latex, answer);
  assert.equal(solve('\\begin{aligned}x+y&=3\\\\x-y&=1\\end{aligned}').latex, answer);
  assert.equal(solve('x=y=3').latex, '\\begin{cases}x=3\\\\y=3\\end{cases}');
});
test('tells no solution from infinitely many', () => {
  assert.deepEqual([solve(['x+y=1', 'x+y=2'])].map((r) => [r.outcome, r.latex]), [['none', null]]);
  const many = solve(['2x+4y=6', 'x+2y=3']);
  assert.deepEqual([many.outcome, many.latex, many.free], ['infinite', 'x=3-2y', ['y']]);
  assert.deepEqual([solve('0x=0')].map((r) => [r.outcome, r.latex, r.free]), [['infinite', null, ['x']]]);
});
test('treats other letters as fixed numbers, and says when that matters', () => {
  const result = solve(['kx+y=1', 'x+ky=1']);
  assert.equal(result.latex, '\\begin{cases}x=\\frac{1}{k+1}\\\\y=\\frac{1}{k+1}\\end{cases}');
  assert.deepEqual(result.assuming, ['k^{2}-1\\ne0']);
  assert.equal(solve(['x+y=1', 'x+y=k']).problem, 'depends');
  assert.deepEqual(solve('ax+b=c', 'a').latex, 'a=\\frac{c-b}{x}');
  assert.deepEqual(solve(['I_1+I_2=3', 'I_1-I_2=1']).unknowns, ['I_{1}', 'I_{2}']);
});
test('refuses what is not linear', () => {
  for (const latex of ['xy=1', '\\frac{2}{x}+y=4', '\\frac{x}{x}+y=2']) assert.equal(solve(latex).problem, 'not-linear', latex);
  assert.equal(solve(['x+y=1', 'x^{2}=1']).line, 1);
  assert.equal(solve('x<3').problem, 'unsupported');
  assert.equal(solve('2=2').problem, 'nothing-to-solve');
  assert.equal(solve('=2x').problem, 'not-an-equation');
  assert.equal(solve([]).problem, 'nothing-to-solve');
});
test('uses letters that have been given a number', () => {
  assert.equal(solve(['kx=1', 'k=2']).latex, 'x=\\frac{1}{2}');
  assert.equal(solve(['y=mx+b', 'm=2', 'b=1', 'x=3']).latex, '\\begin{cases}x=3\\\\y=7\\end{cases}');
  assert.equal(solve(['v=at', 'a=2', 't=3']).latex, 'v=6');
  assert.equal(solve(['x+y=a', 'x-y=b', 'a=3', 'b=1']).latex, '\\begin{cases}x=2\\\\y=1\\end{cases}');
  assert.equal(solve(['x=1', 'x=2']).outcome, 'none');
  assert.equal(solve(['2=k', 'kx=4']).latex, 'x=2');
  assert.equal(solve(['a=2', 'b=a+1', 'bx=6']).latex, 'x=2');
  assert.equal(solve(['x+k=3', 'x=1']).latex, '\\begin{cases}k=2\\\\x=1\\end{cases}');
  assert.match(solve(['d=vt', 'v=60', 't=2']).latex, /d=120/);
  assert.match(solve(['y=mx+b', 'x=1', 'y=2', 'm=3']).latex, /b=-1/);
  assert.match(solve(['v=u+at', 'v=20', 'u=0', 'a=5']).latex, /t=4/);
  // A letter with a number can't be a matrix.
  assert.equal(solve(['A=2', 'Ax=4']).latex, 'x=2');
  assert.deepEqual([solve(['x=1', 'k=\\frac{1}{0}'])].map((r) => [r.problem, r.line]), [['undefined', 1]]);
});

// Found by reviewers: every one of these was once misread without a warning.
const misread = [
  ['simplify', '\\left|2\\left|-3\\right|-10\\right|', '=4'],
  ['simplify', '|1-2|3-4|5-6|', 'ambiguous'],
  ['solve', 'x=1\\quad y=2', 'unsupported'],
  ['solve', '\\begin{aligned}x&=1&y&=2\\end{aligned}', 'unreadable'],
  ['solve', '\\begin{aligned}x+y&=3&(1)\\end{aligned}', 'unreadable'],
  ['solve', '\\begin{cases}x+y=3\\\\[4pt]x-y=1\\end{cases}', '\\begin{cases}x=2\\\\y=1\\end{cases}'],
  ['simplify', '\\frac{dy}{dx}', 'unsupported'],
  ['simplify', '\\frac{\\Delta x}{\\Delta t}', 'unsupported'],
  ['simplify', '\\frac{d}{d+1}', '=\\frac{d}{d+1}'],
  ['solve', 'Ax=b', 'ambiguous'],
  ['solve', '(A-\\lambda I)x=0', 'ambiguous'],
  ['simplify', 'XY-YX', 'ambiguous'],
  ['simplify', 'A_1A_2-A_2A_1', 'ambiguous'],
  ['simplify', 'f^{-1}(x)', 'ambiguous'],
  ['simplify', 'f_1(x)', 'ambiguous'],
  ['simplify', 'P(x)', 'ambiguous'],
  ['simplify', 'y(0)', 'ambiguous'],
  ['solve', 'x(0)=1', 'ambiguous'],
  ['simplify', 'v(2)-v(1)', 'ambiguous'],
  ['simplify', '2x(3)', '=6x'],
  ['simplify', '\\frac{d(x^{2})}{dx}', 'unsupported'],
  ['simplify', '\\frac{-dV}{dx}', 'unsupported'],
  ['simplify', '\\frac{mdv}{dt}', 'unsupported'],
  ['simplify', '\\frac{d^{2}y}{dx^{2}}', 'unsupported'],
  ['simplify', '\\frac{d^{2}}{dx^{2}}y', 'ambiguous'],
  ['simplify', '(dy)/(dx)', 'unsupported'],
  ['simplify', '\\frac{{dy}}{{dx}}', 'unsupported'],
  ['simplify', '\\frac{ad}{bc}', '=\\frac{ad}{bc}'],
  ['simplify', 'rank(M)', 'ambiguous'],
  ['solve', 'let x=2', 'ambiguous'],
  ['simplify', '2xy(x+y)', '=2x^{2}y+2xy^{2}'],
  ['simplify', 'P(1+r)^{2}', '=Pr^{2}+2Pr+P'],
  ['simplify', '2.5e-3', 'ambiguous'],
  ['simplify', '3-2e', '=3-2e'],
  ['simplify', 'abs(-3)', 'ambiguous'],
  ['solve', 'x=2 or x=3', 'ambiguous'],
  ['solve', '\\begin{cases}x+y=3\\\\log x=2\\end{cases}', 'ambiguous'],
  ['simplify', '2V_{tank}', '=2V_{tank}'],
  ['simplify', '2\\frac{1}{2}^{2}', 'ambiguous'],
  ['simplify', '\\frac{1+\\sqrt[3]{2}}{1+\\sqrt[3]{2}}', '=1'],
  ['solve', '(1+\\sqrt[3]{2})x=2+2\\sqrt[3]{2}', 'x=2'],
  // Multiplying by x-\\sqrt{2} would break the answer where x is \\sqrt{2}.
  ['simplify', '\\frac{1}{x+\\sqrt{2}}', '=\\frac{1}{x+\\sqrt{2}}'],
  ['simplify', '2n\\cdot l', '=2l\\cdot n'],
];
for (const [asked, latex, wanted] of misread) {
  test(`${asked} ${latex} gives ${wanted}`, () => {
    const result = asked === 'solve' ? solve(latex) : simplify(latex);
    assert.equal(result.latex ?? result.problem, wanted);
  });
}

test('answers hold for every number that `assuming` allows', () => {
  const at = (latex, x) =>
    attempt(() => evaluate(read(latex)[0].sides[0], undefined, new Map([['x', evaluate(read(x)[0].sides[0])], ['k', fromNumber(3)]])));
  for (const latex of ['\\frac{1}{x+\\sqrt{2}}', '\\frac{x^{2}-2}{x-\\sqrt{2}}', '\\frac{x^{2}-9}{x-k}', '\\frac{x}{x^{2}-x}+\\frac{\\sqrt{2}}{x}', '\\frac{x}{\\sqrt{2}x+x}']) {
    const { latex: answer, assuming } = simplify(latex);
    for (const x of ['0', '1', '3', '-3', '\\sqrt{2}', '-\\sqrt{2}', '\\frac{1}{2}']) {
      if (assuming.some((part) => isZero(at(part.replace('\\ne0', ''), x)))) continue;
      const [before, after] = [at(latex, x), at(answer.slice(1), x)];
      assert.ok(attempt(() => equal(before, after)) === true, `${latex} at ${x}`);
    }
  }
});

// Each entry is [the math, how many functions it usually runs, how many steps it usually spends,
// and the most seconds of processor time it may take].
const hostile = [
  ['(a+b+c+d+x+y+z+w)^{60}', 10900000, 250000, 2.5],
  ['\\sqrt{1000003\\cdot1000033\\cdot1000037}', 51000, 16, 1],
  ['(2^{9000})(3^{4000})', 5000, 101000, 1],
  ['\\sqrt[100]{\\sqrt[100]{2}}', 1300, 6900, 1],
  ['\\sqrt[97]{2}\\cdot\\sqrt[89]{2}', 1500, 25, 1],
  ['\\sqrt[97]{2}+\\sqrt[89]{3}', 1900, 12000, 1],
  ['\\frac{1}{3^{9999}}+\\frac{1}{5^{9999}}+\\frac{1}{7^{9999}}+\\frac{1}{11^{9999}}', 7200, 250000, 1],
  [Array.from({ length: 20 }, (_, i) => `\\frac{1}{${1000 - i}!+1}`).join('+'), 18500, 250000, 1],
  ['\\begin{pmatrix}9^{10000}\\end{pmatrix}^{1000}', 2600, 250000, 1],
  ['\\begin{pmatrix}\\sqrt{2}&\\sqrt{3}&\\sqrt{5}&1\\\\\\sqrt{7}&\\sqrt{11}&2&\\sqrt{13}\\\\3&\\sqrt{17}&\\sqrt{6}&\\sqrt{10}\\\\\\sqrt{14}&1&\\sqrt{15}&\\sqrt{2}\\end{pmatrix}^{-1}', 13600000, 250000, 5.5],
  ['a'.repeat(5000), 5800000, 0, 1.5],
  ['1+'.repeat(2499) + '1', 6400000, 0, 1.5],
  ['-'.repeat(4000) + '1', 24000, 0, 1],
];
for (const [latex, calls, steps, seconds] of hostile) {
  test(`stays fast on ${latex.slice(0, 40)}`, () => staysFast(() => simplify(latex), { calls, steps, seconds }));
}
test('keeps an exact answer that has no decimal', () => {
  assert.deepEqual(simplify('\\pi^{2001}'), { latex: '=\\pi^{2001}', decimal: null, assuming: [] });
});
test('answers can be read back in', () => {
  for (const latex of ['\\frac{1}{1+\\sqrt{2}+\\sqrt{3}}', '\\frac{1}{\\sqrt[3]{40}-\\sqrt{34}}', '\\frac{a}{b}+\\frac{b}{a}', '\\sqrt{2}\\cdot\\sqrt[3]{2}', '\\lambda x+\\pi x', '-\\frac{x+1}{x}']) {
    const { latex: answer } = simplify(latex);
    assert.equal(simplify(answer.slice(1)).latex, answer);
  }
});

// The shared problem bank, made and checked by the test-set team.
const bank = (name) => new URL(`../../testsets/problems/${name}.jsonl`, import.meta.url);
const problems = (name) => (existsSync(bank(name)) ? readFileSync(bank(name), 'utf8').trim().split('\n').map(JSON.parse) : []);
/** Two answers match if their difference is exactly 0. */
const same = (a, b) => simplify(`(${a})-(${b})`).latex === '=0';

test('problem bank: arithmetic and systems', { skip: !existsSync(bank('arithmetic-and-systems')) && 'testsets/ is not merged yet' }, () => {
  const all = problems('arithmetic-and-systems');
  assert.ok(all.length >= 100);
  for (const { id, topic, latex, answer, decimal, solutions } of all) {
    if (topic === 'arithmetic') {
      const result = simplify(latex);
      assert.ok(same(result.latex.slice(1), answer), id);
      const shown = Number((result.decimal ?? result.latex).replace(/^(?:=|\\approx)/, ''));
      assert.ok(Math.abs(shown - Number(decimal)) <= Math.abs(Number(decimal)) * 1e-9, id);
      continue;
    }
    const result = solve(latex);
    assert.equal(result.outcome, { one: 'one', none: 'none', 'infinitely-many': 'infinite' }[solutions], id);
    if (solutions !== 'one') continue;
    const found = Object.fromEntries([...result.latex.matchAll(/([a-z])=(.*?)(?=\\\\|\\end|$)/g)].map(([, name, value]) => [name, value]));
    for (const [name, value] of Object.entries(answer)) assert.ok(same(found[name], value), `${id} ${name}`);
  }
});
