import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { attempt, isOutOfSteps } from '../src/attempt.mjs';
import { add as addPolynomials, term } from '../src/polynomial.mjs';
import { rational, spend } from '../src/rational.mjs';
import { asRational } from '../src/value.mjs';
import { readLine } from '../src/checker/line.mjs';
import { rootsOf } from '../src/checker/solve.mjs';
import { isApproximation } from '../src/checker/series.mjs';
import { check as checkStep, checkLine as checkOnPage } from '../src/checker/check.mjs';
import { derivatives } from '../../formats/test/derivatives.mjs';

// The shared format's own checks need `npm ci` in ../formats. Without it, only they are skipped.
const installed = existsSync(new URL('../../formats/node_modules/ajv', import.meta.url));
const { checkProblems, pageProblems } = installed ? await import('../../formats/validate.mjs') : {};
const { proofProblems } = installed ? await import('../../formats/proof.mjs') : {};

if (!installed && process.env.CI) throw new Error('run npm ci in formats/ first');

// The app would hide a bug in the checker. The tests must not.
const onError = (error) => {
  throw error;
};
const check = (step, options) => checkStep(step, { onError, ...options });
const checkLine = (page, line) => checkOnPage(page, line, { onError });

let count = 0;
const id = () => `00000000-0000-4000-8000-${String(++count).padStart(12, '0')}`;
const quote = (latex) => ({ line: id(), latex });
const stepOf = (from, to, { earlier, beside, assuming } = {}) => ({
  from: [from].flat().map(quote),
  ...(earlier && { earlier: earlier.map(quote) }),
  ...(beside && { beside: beside.map(quote) }),
  ...(assuming && { assuming }),
  to: quote(to),
});

/** Checks a step, and that any hint passes the shared format's own tests. */
function verdict(step) {
  const answer = check(step);
  if (installed) {
    assert.deepEqual(checkProblems(answer), []);
    if (answer.hint) assert.deepEqual(proofProblems(answer.hint), []);
  }
  return answer;
}
const title = (from, to) => `${[from].flat().join(' ; ')}  ->  ${to}`;

/** [from, to, reason, the pieces marked, the corrected line] */
const slips = [
  ['2(x-3)=10', '2x+6=10', 'sign', ['6'], '2x-6=10'],
  ['-2(7t-8)', '=-14t-16', 'sign', ['16'], '=-14t+16'],
  ['4x-[5x-(x-7)]', '=4x-5x+x+7', 'sign', ['7'], '=4x-5x+x-7'],
  ['(x+1)^{2}', '=x^{2}+1', 'expansion', [], '=x^{2}+2x+1'],
  ['2(x+3)', '=2x+3', 'expansion', ['3'], '=2x+6'],
  ['3x-15=8', '3x=8-15', 'moved-term', ['15'], '3x=8+15'],
  ['x=-4x+8', 'x-4x=8', 'moved-term', ['4x'], 'x+4x=8'],
  ['x^{2}=25', 'x=5', 'lost-solution', []],
  ['x^{2}=3x', 'x=3', 'lost-solution', []],
  ['|a-9|=9', 'a-9=9', 'lost-solution', []],
  ['-8p>-13', 'p>\\frac{13}{8}', 'inequality-direction', ['>'], 'p<\\frac{13}{8}'],
  ['3+4\\cdot5', '=24', 'arithmetic', ['24'], '=23'],
  ['3x+4x', '=8x', 'arithmetic', ['8x'], '=7x'],
  [['2a', 'a=5'], '=11', 'arithmetic'],
  ['y=2(x+3)', '=2x+5'],
  ['f(x)=2(x+3)', '=2x+5'],
  ['f(x)=2(x+3)', 'f(x)=2x-6', 'sign'],
  ['=2(x+3)', '=2x-6', 'sign'],
  ['y=mx+b', 'x=\\frac{y+b}{m}', 'moved-term'],
  ['\\begin{cases}2x+3y=24\\\\3x-3y=6\\end{cases}', '5x=18'],
  [['x+y=3', 'x-y=1'], 'x=1'],
  ['\\sqrt{x-2}=3', 'x-2=3'],
  ['x^{2}+2x=5', '(x+1)^{2}=5'],
  ['x^{3}-6x^{2}+11x-6=0', 'x=1\\lor x=2', 'lost-solution'],
  ['\\frac{6}{7}-\\frac{3}{9}', '=\\frac{3}{2}'],
  ['0.5x+1=4', '0.5x=5', 'moved-term'],
  // Signs belong with the number, and a fix must be worth showing.
  ['-5x=20', 'x=4', 'sign', ['4'], 'x=-4'],
  ['x-3=-5', 'x=2', undefined, undefined, 'x=-2'],
  ['x^{2}-9=0', 'x^{2}=-9', 'moved-term', ['9'], 'x^{2}=9'],
  ['x^{2}+5x+6=0', '(x-2)(x-3)=0', 'sign', ['2', '3'], '(x+2)(x+3)=0'],
  ['x^{2}-6x+5=0', '(x+3)^{2}=4', 'sign', ['3'], '(x-3)^{2}=4'],
  ['(x+3)(x-2)=6', 'x+3=6\\lor x-2=6', 'other', []],
  ['3x=12', 'x=12', 'other'],
  ['(x-3)^{2}=4', 'x-3=\\pm4', 'other'],
  ['y=mx+b', '=mx-b', 'sign', ['b'], '=mx+b'],
  ['P=2(l+w)', '=2l+w', 'expansion', ['w'], '=2l+2w'],
  ['A=(a+b)^{2}', '=a^{2}+b^{2}', 'expansion', []],
  ['\\begin{cases}x+y=3\\\\x-y=1\\end{cases}', '\\begin{cases}x=2\\\\y=5\\end{cases}'],
  ['\\begin{cases}y=2x-4\\\\x+4y=2\\end{cases}', 'x+4(2x+4)=2'],
  // Constants that weren't renamed, and formulas rearranged wrongly.
  ['ax+b=c', 'ax=c+b', 'moved-term', ['b'], 'ax=c-b'],
  ['2x+c=10', '2x=10+c', 'moved-term'],
  ['3x+C', '=4x+C'],
  ['F=ma', 'a=Fm'],
  ['A=\\frac{1}{2}bh', 'h=\\frac{A}{2b}'],
  ['gh=\\frac{1}{2}v^{2}', 'v=\\sqrt{gh}'],
  ['2x=4-10', '2x=6'],
  ['x=2-7', 'x=5'],
  ['y=2x+5x', 'y=-3x', 'sign'],
  // These aren't the first terms of a series.
  ['\\sqrt{x^{2}+9}', '=x+3'],
  ['\\sqrt{x^{2}+1}', '=x+1'],
  ['\\frac{1}{1-x}', '=1-x'],
  ['\\frac{1}{1-x}', '=1+x-x^{2}'],
  ['\\frac{1}{1+x}', '=1+x'],
  ['\\sqrt{1+x}', '=1+x'],
  ['(1+x)^{2}', '=1+2x'],
  ['(x+1)^{3}', '=x^{3}+1'],
  ['(1+x)^{3}', '=1+3x+3x^{2}'],
  ['(1+x)^{5}', '=1+x^{5}'],
  ['\\frac{1}{1-x}', '=1+x+x^{2}=5+7x'],
  ['\\frac{x^{2}+1}{x-1}', '=x+1'],
  ['\\frac{1}{\\frac{1}{x}+2}', '=x+2'],
  ['\\frac{x^{2}+x+1}{x}', '=x+1'],
  ['\\frac{1}{x+2}', '=\\frac{1}{x}+\\frac{1}{2}'],
  ['\\frac{x^{2}}{x^{2}+1}', '=\\frac{x^{2}}{x+1}'],
  ['a+b=c', 'a=b-c'],
  ['45000-2000', '=44000'],
  ['23\\cdot1000', '=24000'],
  // Powers with a letter, and letters that aren't constants of integration.
  ['3e^{x}+4e^{x}', '=8e^{x}'],
  ['2(e^{x}-3)', '=2e^{x}-3'],
  ['e^{2x}', '=2e^{x}'],
  ['e^{x+1}', '=e^{x}+e'],
  ['(e^{x}+1)^{2}', '=e^{2x}+1'],
  ['x^{2}e^{x}-2(xe^{x}-e^{x})', '=x^{2}e^{x}-2xe^{x}-2e^{x}'],
  ['4x^{3}e^{3x}+3x^{4}e^{3x}', '=x^{3}e^{3x}(-3x+4)'],
  ['e^{x}', '=1-x'],
  ['2^{n+1}', '=2^{n}+2'],
  ['3\\cdot2^{n}', '=6^{n}'],
  ['x^{n+1}', '=x^{n}+x'],
  ['\\sqrt{x^{4}+9}', '=x^{2}+3'],
  ['\\sqrt{x^{2}+625}', '=x+25'],
  ['3(\\sqrt{x^{4}+1}-2)', '=3\\sqrt{x^{4}+1}-2'],
  ['\\frac{3x}{x+1}', '=3x'],
  ['\\frac{x^{2}+x}{x^{2}+1}', '=x'],
  ['\\frac{1}{x}+\\frac{1}{x^{2}}', '=\\frac{1}{x^{2}}'],
  ['y^{2}=x-10', 'x=y^{2}-10'],
  ['y^{2}=1-x', 'x=1+y^{2}'],
  ['x^{2}+4y^{2}=16', '4y^{2}=16+x^{2}'],
  ['x^{2}+y^{2}=k', 'y^{2}=k+x^{2}'],
  ['y=2(x+c)', 'y=2x-2c'],
  ['v+kt=4', 'v=4+kt'],
  ['v+kt=4', 'v=4+3kt'],
  ['y=kx+3', 'x=\\frac{3-y}{k}'],
  ['v=t+c', 't=v+c'],
  ['v=kt', 't=kv'],
  ['xy=x^{2}+c', 'y=x+c'],
  ['y-kx=4', 'y=4-kx'],
  ['v-kt=4', 'v=4-kt'],
  ['mv=-kx', 'v=\\frac{kx}{m}'],
  ['v^{2}-2kx=9', 'v^{2}=9-2kx'],
  ['Q-mcT=0', 'Q=-mcT'],
  ['y=x(1-kx)', 'y=x+kx^{2}'],
  ['10^{2}-6^{2}', '=63'],
  ['c^{2}=10^{2}+24^{2}', 'c^{2}=675'],
  ['10^{3}+24', '=1034'],
  ['e^{x}(e^{x}+1)', '=e^{2x}'],
  ['(e^{x}+1)^{2}', '=e^{2x}'],
  ['2^{n}+2', '=2^{n}'],
  ['\\frac{1.5x}{x+1}', '=1.5x'],
  // Every way of writing brackets must also pass the shared format's proof.
  ['m\\left(3+x\\right)', '=3m-mx'],
  ['x_{2}(x_{1}+1)', '=x_1x_2-x_2'],
  ['\\beta(3-1)', '=3\\beta'],
  ['a[x+1]', '=ax+2a'],
  ['x+4', '=x+-4', undefined, undefined, '=x+4'],
  ['0.5x=10', 'x=22'],
  ['2\\{x+3\\}', '=2x+3'],
  ['5\\,-\\,(x+3)', '=5-x+3'],
  [' \\begin{cases}x+y=3\\\\x-y=1\\end{cases} ', '2x=5'],
];
for (const [from, to, reason, parts, fix] of slips) {
  test(`slip: ${title(from, to)}`, () => {
    const answer = verdict(stepOf(from, to));
    assert.equal(answer.verdict, 'slip');
    if (reason) assert.equal(answer.hint.reason, reason);
    if (parts) assert.deepEqual(answer.hint.parts.map(({ at }) => to.slice(...at)), parts);
    if (fix) assert.equal(answer.hint.fix, fix);
  });
}

// The app draws a triangle for a tiny slip and a circle for a big one.
for (const [from, to, size] of [
  ['2(x-3)=10', '2x+6=10', 'tiny'],
  ['-5x=20', 'x=4', 'tiny'],
  ['-2x<6', 'x<-3', 'tiny'],
  ['ax+b=c', 'ax=c+b', 'tiny'],
  ['3x-15=8', '3x=-7', 'tiny'],
  ['2x+3x', '=6x', 'tiny'],
  ['0.2+0.3', '=0.6', 'tiny'],
  ['2(n+1)', '=2n+1', 'tiny'],
  ['P=2(l+w)', '=2l+w', 'tiny'],
  ['x+3=10', 'x=8', 'tiny'],
  ['2x=8', 'x=5', 'tiny'],
  ['2x+4=10', '2x=5', 'tiny'],
  ['8z+4>8', '8z>12', 'tiny'],
  ['7+5+2', '=12+3', 'tiny'],
  ['2x+3+4', '=2x+3+5', 'tiny'],
  ['x^{2}\\cdot x^{3}', '=x^{6}', 'tiny'],
  ['x^{2}+5x+6', '=(x+2)(x+4)', 'tiny'],
  ['x^{2}-5x+6=0', 'x=1\\lor x=3', 'tiny'],
  ['x^{2}-5x+6=0', '(x-1)(x-3)=0', 'tiny'],
  ['x+3=3', 'x=1', 'tiny'],
  ['3e^{2t}+4e^{2t}', '=8e^{2t}', 'tiny'],
  ['2(e^{x}+3)', '=2e^{x}+5', 'tiny'],
  ['(e^{x}+1)^{2}', '=e^{2x}+3e^{x}+1', 'tiny'],
  ['e^{2x}e^{3x}', '=e^{6x}', 'tiny'],
  ['(e^{x})^{2}', '=e^{3x}', 'tiny'],
  ['2^{x}\\cdot2^{x}', '=2^{3x}', 'tiny'],
  ['x\\sqrt{x}', '=x^{\\frac{5}{2}}', 'tiny'],
  ['\\sqrt{x^{6}}', '=x^{4}', 'tiny'],
  ['\\frac{x^{2}}{x^{5}}', '=x^{-2}', 'tiny'],
  ['\\frac{1}{x^{3}}', '=x^{3}', 'tiny'],
  ['(e^{x}+1)^{2}', '=e^{2x}+1', 'big'],
  ['x^{2}=49', 'x=8', 'big'],
  ['\\sqrt{18}+\\sqrt{8}', '=\\sqrt{26}', 'tiny'],
  ['\\sqrt{9+16}', '=\\sqrt{24}', 'tiny'],
  ['2x=\\sqrt{12}', 'x=\\sqrt{6}', 'tiny'],
  ['x^{2}=5', 'x=\\sqrt{6}\\lor x=-\\sqrt{5}', 'tiny'],
  ['x^{2}=7', 'x=\\pm\\sqrt{6}', 'tiny'],
  ['x^{2}-5x+5=0', 'x=\\frac{5\\pm\\sqrt{6}}{2}', 'tiny'],
  ['2\\sqrt[3]{2}', '=\\sqrt[3]{4}', 'tiny'],
  ['x^{2}', '=8x-14', 'big'],
  ['e^{2x}-3e^{x}+2=0', 'x=1', 'big'],
  ['2^{x}=8', 'x=4', 'tiny'],
  ['e^{x}=1', 'x=2', 'tiny'],
  ['2^{x+1}=8', 'x=3', 'tiny'],
  ['\\sqrt{4x+8x}', '=\\sqrt{13x}', 'tiny'],
  ['\\sqrt{8x}', '=2\\sqrt{3x}', 'tiny'],
  ['\\sqrt{5+\\sqrt{16}}', '=\\sqrt{5+5}', 'tiny'],
  ['3+4', '=8=9', 'big'],
  ['5x+2x+1', '=8x+1=9x', 'big'],
  ['\\frac{x}{2}+\\frac{x}{3}', '=\\frac{x}{5}', 'big'],
  ['\\frac{1}{2}+\\frac{1}{3}', '=\\frac{2}{5}', 'big'],
  ['-3(2x-4)', '=-6x-4', 'big'],
  ['4(x-7)', '=4x+33', 'big'],
  ['3-x>5', 'x>2', 'big'],
  ['-2x<6', 'x<3', 'big'],
  ['x-(2-3x+5)', '=x-2-3x+5', 'big'],
  ['(x+3)^{2}', '=x^{2}+9', 'big'],
  ['x^{2}=25', 'x=5', 'big'],
  ['2x+3y+4x+5y', '=7x+9y', 'big'],
  ['F=ma', 'a=Fm', 'big'],
  ['(x+3)(x-2)=6', 'x+3=6\\lor x-2=6', 'big'],
]) {
  test(`${size} slip: ${title(from, to)}`, () => assert.equal(verdict(stepOf(from, to)).hint?.size, size));
}

const right = [
  ['2(x-3)=10', '2x-6=10'],
  ['2x=10', 'x=5'],
  ['(x+1)^{2}', '=x^{2}+2x+1'],
  ['x^{2}=4', 'x=\\pm2'],
  ['x^{2}+x-1=0', 'x=\\frac{-1\\pm\\sqrt{5}}{2}'],
  ['x=2', 'x^{2}=4'],
  ['\\frac{x^{2}-1}{x-1}', '=x+1'],
  ['y=mx+b', 'x=\\frac{y-b}{m}'],
  [['2a', 'a=5'], '=10'],
  ['\\begin{cases}x+y=3\\\\x-y=1\\end{cases}', 'x=2'],
  ['x^{3}=8', 'x=2'],
];
for (const [from, to] of right) {
  test(`holds: ${title(from, to)}`, () => assert.deepEqual(verdict(stepOf(from, to)), { verdict: 'holds' }));
}

// The corrected line is left out when it would look odd or say nothing new.
for (const [from, to] of [['0.2+0.3', '=0.6'], ['(x+1)^{20}', '=x^{20}+1'], ['x+1=3', 'x=3'], ['2x>6', 'x>6'], ['(x-1)(x-2)=2', 'x-1=2\\lor x-2=2']]) {
  test(`no fix shown: ${title(from, to)}`, () => {
    const answer = verdict(stepOf(from, to));
    assert.equal(answer.verdict, 'slip');
    assert.equal(answer.hint.fix, undefined);
  });
}

// A lost solution must not count as proven right.
for (const [from, to] of [
  ['x\\sqrt{x+2}=2x', '\\sqrt{x+2}=2'],
  ['mgh=\\frac{1}{2}mv^{2}', 'mgh=mv^{2}'],
  ['ax=2a', 'ax=5a'],
  ['kx=ky', 'kx=-ky'],
  ['m(v-u)=mat', 'mv+mu=mat'],
  ['\\begin{cases}xy=x\\\\x+y=3\\end{cases}', 'x=0'],
  ['x|x-3|=2x', '|x-3|=2'],
  [[...Array(17).keys()].map((n) => `x=${n}`).join('\\lor '), [...Array(16).keys()].map((n) => `x=${n}`).join('\\lor ')],
]) {
  test(`not proven right: ${title(from, to)}`, () => assert.notEqual(verdict(stepOf(from, to)).verdict, 'holds'));
}

// Correct or reasonable work that numbers alone would call wrong.
const quiet = {
  'the shared list': [
    ['x=2', 'x^{2}+1'],
    ['x^{2}-4', 'x^{2}-4=0'],
    ['2x+6=10', '=2x'],
    ['2x+6=10', 'y=x+1'],
    ['y=2x+3', 'x=0'],
    ['x^{2}+1', '=2^{2}+1'],
    ['y=2x+3', 'x=2y+3'],
    ['y=x^{2}', '\\frac{dy}{dx}=2x'],
    ['x^{5}-x-1=0', 'x=1'],
    ['x^{2}=4', 'x=2', { beside: ['x=-2'] }],
    ['(x-2)(x+1)=0', 'x=2', { earlier: ['\\sqrt{x+2}=x', 'x+2=x^{2}'] }],
    ['x=6\\lor x=-4', 'x=6', { earlier: ['x>0'] }],
    ['y=x+1', 'y=x+2', { assuming: ['x-x\\ne0'] }],
  ],
  'inverse functions, solved in one go': [['y=2x+3', 'y=\\frac{x-3}{2}'], ['y=2x+3', '2y+3=x']],
  'rounding without saying so': [
    ['\\frac{2}{3}', '=0.67'],
    ['3x=2', 'x=0.667'],
    ['x=0.667', '3x-2=0'],
    ['\\sqrt{2}', '=1.41'],
    ['\\frac{100}{3}', '=33'],
    ['2\\pi', '=6.28'],
  ],
  'dividing by a letter that is surely not zero': [['ax=a^{2}b', 'x=ab'], ['xy=y^{2}', 'x=y'], ['(a-1)x=a(a-1)', 'x=a']],
  'lengths and speeds are positive': [
    ['c^{2}=a^{2}+b^{2}', 'c=\\sqrt{a^{2}+b^{2}}'],
    ['v^{2}=2gh', 'v=\\sqrt{2gh}'],
    ['c^{2}=25', 'c=5', { earlier: ['c^{2}=a^{2}+b^{2}'] }],
    ['\\sqrt{16t^{2}}', '=4t'],
    ['|x-3|', '=x-3'],
    ['ax<b', 'x<\\frac{b}{a}'],
  ],
  'an inequality turned into its boundary': [['x^{2}-4>0', 'x^{2}-4=0'], ['x^{2}-4=0', 'x>2'], ['x^{2}-4=0', 'x\\ne2']],
  'bounds': [['\\frac{1}{n^{2}+1}', '<\\frac{1}{n}']],
  'renaming a constant': [
    ['y=2x+2C', 'y=2x+C'],
    ['\\frac{y^{2}}{2}=x+C', 'y^{2}=2x+C'],
    ['y=e^{x+C}', 'y=Ce^{x}'],
    ['|y|=e^{c}e^{x}', 'y=ce^{x}'],
    ['\\frac{y^{2}}{2}=x+c', 'y^{2}=2x+c'],
    ['x^{2}+2C_{1}x', '=x^{2}+C_{1}x'],
  ],
  'differentials': [
    ['ydy=xdx', 'ydy=dx'],
    // Right and wrong steps, in every way of writing them that the proof checker knows.
    ['d(x^{2})', '=2x d x'],
    ['d(x^{2})', '=2x\\,d x'],
    ['d(x^{2})', '=3x\\,d x'],
    ['d(x^{2})', '=2x{d}x'],
    ['d(x^{2})', '=2x{d}{x}'],
    ['d(x^{2})', '=2x\\,d(x)'],
    ['d(x^{2})', '=2x\\mathrm{d} x'],
    ['x^{2}{d}x', '=3x^{2}{d}x'],
    ['\\frac{{d}}{{d}x}(x^{2}+x)', '=2x+\\frac{{d}}{{d}x}x'],
    ['\\frac{{d}}{{d}x}(x^{2}+x)', '=3x+\\frac{{d}}{{d}x}x'],
    ['\\frac{3d}{dx}x^{2}', '=5x\\frac{d}{d}'],
    ['\\frac{2d}{d(x)}x^{2}', '=\\frac{4d}{d}x'],
    ['(d(x))^{-1}d(x^{2})', '=2x\\frac{d}{d}'],
    ['\\int 2x d x', '=x^{2}+d'],
    ['\\partial x+x', '=3\\partial x+x'],
    ['x d t=2t d t', 'x d t=3t d t'],
    ['\\lambda d\\lambda', '=2\\lambda d\\lambda'],
    ['d(x^{2}+1)', '=d(x^{2})'],
    ['d(3x+1)', '=d(3x)'],
    ['2x+6=10', '2x=16', { earlier: ['2x\\,d x+6d x=10d x'] }],
    ['2x+d=10', '2x=10+d', { beside: ['x\\,d x=2d x+1'] }],
    ['t d t', '=3t d t'],
    // d(y)= is a small change here, because another d follows or y isn't on the right.
    ['d(y)=2x d x', 'd(y)=2x'],
    ['d(y)=2x d x', 'd(y)=3y'],
    ['d(x)=2t\\,d(t)', '=3t\\,d(t)'],
    ['d(u)=2x', '=3x'],
  ],
  'a finished answer, then something else': [
    ['x=3', 'x=5', { earlier: ['x^{2}-8x+15=0'] }],
    ['x=3', 'x=5'],
    ['x=-\\frac{9}{8}', '-3x-17=11'],
    ['x=\\pm3', 'x=3'],
    ['x>3', 'x>5'],
  ],
  'the next equation of a system': [['x+y=5', 'x-y=1'], ['y=2x+3', 'y=-x+9'], ['x+y=5', '\\begin{cases}x+y=5\\\\x-y=1\\end{cases}']],
  'one of many solutions': [['\\begin{cases}x-y=0\\\\2x-2y=0\\end{cases}', '\\begin{cases}x=1\\\\y=1\\end{cases}']],
  'picking numbers for free letters': [[['x^{2}+y', 'x=3'], '=9+2']],
  'an equals sign that means the derivative or integral': [
    ['x^{3}', '=3x^{2}'],
    ['2x', '=x^{2}'],
    ['y=x(x+1)', 'y=2x+1'],
    ['3x^{2}+1', '=x^{3}+x'],
  ],
  'matrices written as letters': [['(I+A)(I-A)', '=I-A^{2}'], ['|2A|', '=8|A|']],
  'run-on work after an equation': [['=2x', '=2x+5', { earlier: ['2x+6=4x+11'] }]],
  'powers of negative numbers that not everyone defines': [['x^{\\frac{2}{3}}=4', 'x=8']],
  'things we can not read': [
    ['2x+', '2x+6=10'],
    ['\\sin(x)=1', 'x=2'],
    ['2x=4', 'x=3', { earlier: ['\\sin(x)=1'] }],
    ['x^{2}=5', 'x=\\pm1\\pm2'],
    ['3\\times4', '=11'],
    ['x^{2}=-4', 'x=2'],
    ['x\\approx2', 'x=3'],
  ],
  'no letters left after an impossible start': [['x=x+1', '2x=2x+3']],
  'another case with one sign changed': [
    ['N+mg=\\frac{mv^{2}}{r}', 'N-mg=\\frac{mv^{2}}{r}'],
    ['F-mg=ma', 'F+mg=ma'],
    ['v^{2}=u^{2}+2as', 'v^{2}=u^{2}-2as'],
    ['y-3=2(x-1)', 'y-3=-2(x-1)'],
    ['y=(x-2)^{2}+1', 'y=(x+2)^{2}+1'],
    ['2(x+y)=10', '2(x-y)=10'],
    ['x+5=2(y+5)', 'x-5=2(y-5)'],
  ],
  'slopes near the edge of a root, and several at once': [
    ['\\sqrt{1-x^{2}}', '=-\\frac{x}{\\sqrt{1-x^{2}}}'],
    ['\\sqrt{1-x}', '=-\\frac{1}{2\\sqrt{1-x}}'],
    ['\\sqrt{x-4}', '=\\frac{1}{2\\sqrt{x-4}}'],
    ['x\\sqrt{1-x^{2}}', '=-\\frac{1}{3}(1-x^{2})^{\\frac{3}{2}}'],
    ['x^{2}y^{3}', '=6xy^{2}'],
    ['4xy', '=x^{2}y^{2}'],
    ['x^{5}', '=60x^{2}'],
    ['x^{100}', '=100x^{99}'],
    ['3x^{2}-6x=0', '6x-6=0'],
  ],
  'more running equals signs': [
    ['\\sqrt{9+16}', '=9+16=25=5'],
    ['3^{2}+4^{2}', '=\\sqrt{25}=5'],
    ['2\\cdot3+4', '=6=10'],
    ['3^{2}+4^{2}', '=25=5'],
    ['12\\cdot2', '=1+24=25'],
  ],
  'big round numbers': [
    ['299792458\\cdot2', '=6\\cdot10^{8}'],
    ['60\\cdot60\\cdot24\\cdot365', '=3\\cdot10^{7}'],
    ['1234\\cdot56', '=69000'],
  ],
  'vectors, ohms and degrees': [
    ['|a|^{2}+2a\\cdot b+|b|^{2}', '=|a|^{2}+|b|^{2}'],
    ['2k\\Omega+500\\Omega', '=2.5k\\Omega'],
    ['\\frac{\\pi}{4}', '=45'],
  ],
  // From here on, found by reviewers.
  'the negative root, or a smaller first letter': [
    ['v^{2}=2gh', 'v=-\\sqrt{2gh}'],
    ['y=\\pm\\sqrt{25-x^{2}}', 'y=-\\sqrt{25-x^{2}}'],
    ['y=x^{2}', 'x=-\\sqrt{y}'],
    ['|v|=at', 'v=-at'],
    ['x^{2}=y^{2}', 'x=-y'],
    ['|x|', '=-x'],
    ['|x-3|', '=3-x'],
    ['|x^{2}-4|', '=4-x^{2}'],
    ['\\sqrt{(1-x)^{2}}', '=1-x'],
    ['\\sqrt{(a-b)^{2}}', '=a-b'],
    ['|a-b|=c', 'a-b=c'],
    ['|1-y|=Ae^{-x}', '1-y=Ae^{-x}'],
    ['(R-h)^{2}=R^{2}-a^{2}', 'R-h=\\sqrt{R^{2}-a^{2}}'],
    ['\\frac{a}{x^{2}}=\\frac{b}{(d-x)^{2}}', '\\sqrt{a}(d-x)=\\sqrt{b}x'],
    ['|x-9|>y', 'x-9>y'],
    ['(x-1)(y^{3}+y)=x^{2}-1', 'y^{3}+y=x+1'],
  ],
  'slopes that are not polynomials': [
    ['\\frac{1}{x}', '=-\\frac{1}{x^{2}}'],
    ['\\sqrt{x}', '=\\frac{1}{2\\sqrt{x}}'],
    ['x^{-1}', '=-x^{-2}'],
    ['y=e^{2x}', 'y=2e^{2x}'],
    ['xe^{x}', '=e^{x}+xe^{x}'],
    ['f(x)=\\frac{1}{x}', 'f(x)=-\\frac{1}{x^{2}}'],
    ['\\frac{x}{x+1}', '=\\frac{1}{(x+1)^{2}}'],
    ['\\frac{1}{x^{2}}', '=-\\frac{1}{x}'],
    ['\\frac{1}{\\sqrt{x}}', '=2\\sqrt{x}'],
    ['f(x)=x^{4}', '=12x^{2}'],
  ],
  'a second curve or equation': [
    ['y=\\sqrt{x}', 'y=x^{2}'],
    ['y=\\frac{1}{x}', 'y=x'],
    ['y=e^{x}', 'y=x'],
    ['y=|x|', 'y=x+2'],
    ['y=(x-1)^{2}', 'y=x+1'],
    ['y=x(4-x)', 'y=x'],
    ['x+y=5', 'y=2x-1'],
    ['x+y=9', 'x=2y'],
    ['a=2b+1', 'a+b=7'],
    ['3x+2y=6', 'y=x-2'],
    ['x^{2}+y^{2}=25', 'y=x+1'],
    ['2(x+y)=20', 'xy=24'],
    ['y-2=3(x-1)', 'y-2=-\\frac{1}{3}(x-1)'],
  ],
  'the next answer, or one that was picked': [
    ['x=\\frac{\\pi}{4}', 'x=\\frac{5\\pi}{4}'],
    ['x=1+\\sqrt{5}', 'x=1-\\sqrt{5}'],
    ['x=\\frac{-4+6}{2}', 'x=\\frac{-4-6}{2}'],
    ['x=2+3', 'x=2-3'],
    ['t=0\\lor t=\\frac{20}{4.9}', 't=4.08'],
    ['x=\\pm\\sqrt{5}', 'x=\\sqrt{5}'],
    ['x=\\frac{3\\pm\\sqrt{17}}{2}', 'x=3.56'],
    ['x=2\\pm3', 'x=5'],
    ['x-2=0\\lor x+3=0', 'x-2=0'],
    ['\\frac{-2\\pm4}{2}', '=1'],
    ['\\begin{cases}x+y=10\\\\xy=24\\end{cases}', 'x=4'],
    [['h=20t-5t^{2}', 'h=15'], 't=1'],
    ['x=\\frac{\\pi}{4}+2\\pi n\\lor x=\\frac{5\\pi}{4}+2\\pi n', 'x=\\frac{\\pi}{4}+\\pi n'],
  ],
  'the second of two cases': [
    ['x-2=0', 'x+1=0'],
    ['2x-3=5', '2x-3=-5'],
    ['x+2>0', 'x-3>0'],
    ['x-3\\ge0', '5-x>0'],
    ['2x-1<3', '2x-1>-3'],
  ],
  'whole numbers and positive letters in inequalities': [
    ['\\frac{1}{n}<0.01', 'n>100'],
    ['\\frac{1}{n+1}<\\frac{1}{100}', 'n+1>100'],
    ['\\frac{2}{n^{3}}<0.001', 'n^{3}>2000'],
    ['n^{2}>100', 'n>10'],
    ['\\frac{1}{x}<2', '1<2x'],
  ],
  'more kinds of rounding': [
    ['x^{2}-3x-2=0', 'x=3.56', { beside: ['x=-0.56'] }],
    ['1000\\pi', '=3140'],
    ['x+10^{-3}', '=x'],
    ['6371\\cdot10^{3}x', '=6400\\cdot10^{3}x'],
    ['10^{8}\\cdot3\\cdot2', '=599600000'],
    ['2^{64}', '=18446744073709552000'],
    ['3^{40}', '=12157665459056929000'],
    ['3\\cdot10^{8}\\cdot2', '=599600000'],
    ['x=\\frac{3\\cdot10^{8}}{2}', 'x=149900000'],
    ['9\\cdot10^{9}\\cdot2', '=17980000000'],
    ['\\frac{4}{3}\\pi\\cdot10^{3}', '=4190'],
    ['x=\\frac{2000}{3}', 'x=670'],
    ['100\\pi r^{2}', '=314r^{2}'],
    ['\\frac{100}{3}x', '=33x'],
    ['\\pi r^{2}', '=\\frac{22}{7}r^{2}'],
    ['\\frac{1}{7}', '=0.1'],
    ['\\frac{1}{6}', '=0.2'],
    ['9x+4.4=15', 'x=1'],
    ['y=100\\cdot2^{\\frac{t}{5}}', 'y=100e^{0.14t}'],
    ['100\\cdot2^{\\frac{t}{10}}', '=100(1.07)^{t}'],
    ['A=\\sqrt{2}xy', '=1.41xy'],
  ],
  'units, and letters that are not numbers': [
    ['2km+500m', '=2.5km'],
    ['5cm+20mm', '=7cm'],
    ['1m+20cm', '=120cm'],
    ['1+x+\\frac{x^{2}}{2}+O(x^{3})', '=1+x+O(x^{2})'],
    ['(2+3j)(1+j)', '=-1+5j'],
    ['y(x+1)', '=yx+2y'],
  ],
  'running equals signs': [['12\\cdot2', '=24+1=25'], ['12\\cdot2', '=24\\cdot3=72'],  ['y=-x^{2}+4', 'y=0=-x^{2}+4']],
  'an expression set to zero': [
    ['=(x-2)(x+2)', '(x-2)(x+2)=0', { earlier: ['f(x)=x^{2}-4'] }],
    ['=(x-2)(x-3)', 'x=2\\lor x=3'],
  ],
  'inverses with roots': [
    ['y=\\sqrt{x+1}', 'x=\\sqrt{y+1}'],
    ['y=\\sqrt{x+1}', 'x^{2}=y+1'],
    ['y=\\frac{1}{\\sqrt{x}}', 'x=\\frac{1}{\\sqrt{y}}'],
    ['y=|x|+1', 'x=|y|+1'],
  ],
  'the first terms of a series': [
    ['\\frac{1}{1-x}', '=1+x+x^{2}'],
    ['\\frac{1}{1-x}', '=1+x'],
    ['f(x)=\\frac{1}{1-x}', 'f(x)=1+x+x^{2}+x^{3}'],
    ['y=\\frac{1}{1+x^{2}}', 'y=1-x^{2}+x^{4}'],
    ['\\sqrt{1+x}', '=1+\\frac{x}{2}-\\frac{x^{2}}{8}'],
    ['\\sqrt{x}', '=1+\\frac{1}{2}(x-1)'],
    ['\\sqrt{x}', '=2+\\frac{x-4}{4}'],
    ['e^{x}', '=1+x+\\frac{x^{2}}{2}'],
    ['e^{-x^{2}}', '=1-x^{2}+\\frac{x^{4}}{2}'],
    ['(1+x)^{n}', '=1+nx'],
    ['\\frac{GM}{(R+h)^{2}}', '=\\frac{GM}{R^{2}}(1-\\frac{2h}{R})'],
    ['\\frac{1}{\\sqrt{1-\\frac{v^{2}}{c^{2}}}}', '=1+\\frac{v^{2}}{2c^{2}}'],
    ['K=mc^{2}(\\frac{1}{\\sqrt{1-\\frac{v^{2}}{c^{2}}}}-1)', 'K=\\frac{1}{2}mv^{2}'],
    ['1+x+x^{2}+x^{3}', '=\\frac{1}{1-x}'],
    ['\\sqrt{x}', '=10+\\frac{x-100}{20}'],
    ['\\sqrt{x}', '=\\frac{1}{2}+(x-\\frac{1}{4})'],
    ['\\sqrt[3]{x}', '=4+\\frac{x-64}{48}'],
    ['\\frac{1}{x}', '=\\frac{1}{5}-\\frac{x-5}{25}'],
    ['\\frac{1}{x}', '=\\frac{1}{a}-\\frac{x-a}{a^{2}}'],
    ['\\sqrt{x+5}', '=4+\\frac{x-11}{8}'],
    ['\\frac{1}{1-x-y}', '=1+x+y'],
    ['\\sqrt{1+x+y}', '=1+\\frac{x}{2}+\\frac{y}{2}'],
    ['\\frac{1}{(1-x)(1-y)}', '=1+x+y+xy'],
    ['(a+x)^{n}', '=a^{n}+na^{n-1}x'],
    ['(x+h)^{n}', '=x^{n}+nx^{n-1}h'],
    ['\\frac{e^{x}}{x}', '=\\frac{1}{x}+1+\\frac{x}{2}'],
    ['\\frac{1}{x^{2}+x^{3}}', '=\\frac{1}{x^{2}}-\\frac{1}{x}+1'],
    ['\\frac{1}{1-\\frac{1}{x}}', '=1+\\frac{1}{x}+\\frac{1}{x^{2}}'],
    ['\\sqrt{x^{2}+1}', '=x+\\frac{1}{2x}'],
    ['\\sqrt{x^{2}+x}', '=x+\\frac{1}{2}'],
    ['\\frac{x}{x+1}', '=1-\\frac{1}{x}'],
    ['\\frac{1}{1-x}+\\frac{1}{1+x}', '=1+x+x^{2}+\\frac{1}{1+x}'],
    ['\\frac{1}{\\sqrt{1+x}}', '=\\frac{1}{1+\\frac{x}{2}}'],
    ['\\frac{e^{x}-1}{x}', '=\\frac{1+x-1}{x}=1'],
    ['\\frac{\\sqrt{1+x}-1}{x}', '=\\frac{1+\\frac{x}{2}-1}{x}'],
    ['\\frac{1+x}{1-x}', '=(1+x)(1+x+x^{2})'],
    ['\\frac{5}{(1-x)(1+2x)}', '=5(1+x)(1-2x)'],
    ['\\frac{1}{1-100x}', '=1+100x+10000x^{2}'],
    ['-1+\\sqrt{1+x}', '=\\frac{x}{2}'],
    ['(\\sqrt{1+x}-1)^{2}', '=\\frac{x^{2}}{4}'],
    ['\\frac{2}{\\sqrt{1+x}-1}', '=\\frac{4}{x}'],
    ['\\frac{x^{2}}{0.1-x}', '=\\frac{x^{2}}{0.1}'],
    ['\\frac{x^{3}}{e^{x}-1}', '=x^{3}e^{-x}'],
    ['\\frac{e^{x}+e^{-x}}{2}', '=\\frac{e^{x}}{2}'],
    ['\\frac{x^{2}}{1.5\\cdot10^{-3}-x}', '=\\frac{x^{2}}{0.0015}'],
    ['\\frac{x^{2}}{(0.10)-x}', '=\\frac{x^{2}}{0.10}'],
    ['\\frac{0.1a^{2}}{1-a}', '=0.1a^{2}'],
    ['x^{3}\\frac{1}{e^{x}-1}', '=x^{3}e^{-x}'],
    ['(e^{x}-1)^{-1}', '=e^{-x}'],
    ['\\frac{1}{2}(e^{x}+e^{-x})', '=\\frac{1}{2}e^{x}'],
    ['e^{-t}+e^{-5t}', '=e^{-t}'],
    ['\\sqrt{26}', '=5+\\frac{1}{10}'],
    ['e', '=1+1+\\frac{1}{2}+\\frac{1}{6}'],
    ['(1+x)^{5}', '=1+5x'],
    ['(1-x)^{4}', '=1-4x'],
    ['E^{2}=p^{2}c^{2}+m^{2}c^{4}', 'E=mc^{2}+\\frac{p^{2}}{2m}'],
  ],
  'a constant that takes in a minus sign': [
    ['-y=x+c', 'y=-x+c'],
    ['-\\frac{1}{y}=x+c', '\\frac{1}{y}=-x+c'],
    ['-\\frac{1}{v}=kt+c', '\\frac{1}{v}=-kt+c'],
    ['-\\frac{y^{2}}{2}=\\frac{x^{2}}{2}+c', '\\frac{y^{2}}{2}=-\\frac{x^{2}}{2}+c'],
    ['-xy=x^{2}+c', 'xy=-x^{2}+c'],
    ['-(y-1)=x+c', 'y-1=-x+c'],
    ['-y=x+c', '-x+c=y'],
    ['\\frac{-1}{y}=x+c', 'y=\\frac{1}{c-x}'],
    ['\\frac{-1}{y}=x+k', '\\frac{1}{y}=-x+k'],
    ['\\frac{y^{-1}}{-1}=x+c', 'y^{-1}=-x+c'],
    ['y=-(x+c)', 'y=-x+c'],
    ['y=-x(x+c)', 'y=-x^{2}+cx'],
    ['y=\\frac{x^{2}+c}{-x}', 'y=-x+\\frac{c}{x}'],
    ['x-y=ce^{x}', 'y=x+ce^{x}'],
    ['1-y^{2}=cx^{2}', 'y^{2}=1+cx^{2}'],
    ['1-\\frac{y}{x}=cx', '\\frac{y}{x}=1+cx'],
    ['-\\frac{1}{2y^{2}}=x+c', 'y=\\frac{1}{\\sqrt{c-2x}}'],
    ['\\frac{P-1}{P}=ke^{-t}', 'P=\\frac{1}{1+ke^{-t}}'],
    ['\\frac{P}{P-1}=ce^{t}', 'P=\\frac{1}{1+ce^{-t}}'],
    ['y-x^{2}+c=0', 'y=x^{2}+c'],
    ['-\\frac{1}{A}=t+c', 'A=\\frac{1}{c-t}'],
    ['y=2x-c', '2x=y-c'],
    ['1-y=\\frac{k}{x}', 'y=1+\\frac{k}{x}'],
    ['1-y=kx', 'y=1+kx'],
    ['y-1=-kx', 'y=1+kx'],
    ['1-\\frac{y}{x}=kx', 'y=x+kx^{2}'],
    ['1-\\frac{y^{2}}{x^{2}}=\\frac{k}{x}', 'y^{2}=x^{2}+kx'],
    ['\\frac{y-1}{y}=kx', 'y=\\frac{1}{1+kx}'],
    ['1-y=2ke^{x}', 'y=1+2ke^{x}'],
    ['1-y=e^{-x}k', 'y=1+ke^{-x}'],
    ['xy=-k', 'y=\\frac{k}{x}'],
    ['-ye^{x}=k', 'y=ke^{-x}'],
    ['ax-y=c', 'y=ax+c'],
    ['y-ax=-c', 'y=ax+c'],
    ['v^{2}-2gh=c', '2gh=v^{2}+c'],
    ['-\\theta=t+c', '\\theta=-t+c'],
    ['-y=ax+c', 'y=-ax+c'],
    ['-y=x+k', 'y=k-x'],
    ['-v=gt+c', 'v=-gt+c'],
    ['-v=gt+c_1', 'v=-gt+c_1'],
    ['-\\frac{1}{y}=x+c', 'y=\\frac{1}{c-x}'],
    ['-\\frac{1}{2y^{2}}=x+c', 'y^{2}=\\frac{1}{c-2x}'],
    ['x^{2}-y=c', 'y=x^{2}+c'],
    ['3-y=ce^{-x}', 'y=3+ce^{-x}'],
    ['1-2y=ce^{-2x}', 'y=\\frac{1}{2}+ce^{-2x}'],
    ['-\\frac{y}{x}=x+c', 'y=cx-x^{2}'],
    ['1-y=\\frac{c}{x}', 'y=1+\\frac{c}{x}'],
  ],
  'a continued bound': [['<n^{2}+1', 'n^{2}<n^{2}+1']],
};
for (const [why, steps] of Object.entries(quiet)) {
  for (const [from, to, more] of steps) {
    test(`quiet, ${why}: ${title(from, to)}`, () => assert.notEqual(verdict(stepOf(from, to, more)).verdict, 'slip'));
  }
}


// Behind each line comes a right step, 2x dx is d(x^{2}), and then a wrong sum. The checker can't judge either.
for (const latex of derivatives) {
  for (const [from, to] of [
    [`${latex}+2x\\,dx`, `${latex}+d(x^{2})`],
    [`${latex}+3x+4x`, `${latex}+8x`],
  ]) {
    test(`unsure beside a derivative: ${title(from, to)}`, () => {
      // A full equation can't follow an expression, so an expression goes on with an equals sign.
      let next = `=${to}`;
      if (latex.includes('=')) {
        next = to;
      }
      assert.deepEqual(verdict(stepOf(from, next)), { verdict: 'unsure' });
    });
  }
}

// A d is often a plain letter, for a distance or a difference. Those slips still get a mark.
for (const [from, to] of [
  ['2d+3d', '=6d'],
  ['d(b+c)', '=bd+c'],
  ['\\frac{d}{4}+3=7', 'd+3=28'],
  ['d=mx+b', 'x=\\frac{d}{m}-b'],
  ['\\frac{3}{d}x+\\frac{3}{d}x', '=\\frac{9}{d}x'],
  ['\\sqrt{d}x+\\sqrt{d}x', '=3\\sqrt{d}x'],
  ['3v_{d}t+v_{d}t', '=5v_{d}t'],
  ['d(d^{2}-1)', '=d^{3}-1'],
  ['d(2d)', '=2d'],
  // Here d(t) is the name of a function, such as the distance after a time t.
  ['d(t)=2(t+3)', 'd(t)=2t+3'],
  ['d(t)=2(t+3)', '=2t+3'],
  ['d(t)=(t+3)^{2}', 'd(t)=t^{2}+9'],
  ['d(x)=3x-(x-5)', 'd(x)=2x-5'],
  ['d(t)=60\\cdot2+20', '=150'],
]) {
  test(`a plain d still gets a mark: ${title(from, to)}`, () => {
    const step = stepOf(from, to);
    assert.equal(verdict(step).verdict, 'slip');
  });
}

test('a function called d higher up on the page changes nothing', () => {
  assert.equal(onPage([['d(t)=60t+20'], ['60t+20=140', [0]], ['60t=160', [1]]], 2), 'slip');
  assert.equal(onPage([['d(t)=60t+20'], ['d(t)=140', [0]], ['60t+20=140', [1]], ['60t=160', [2]]], 3), 'slip');
});

// The checker finds these slips by itself, and `verdict` asks the proof checker to accept their tiny powers.
for (const [from, to] of [
  ['(10^{-16})^{2}\\cdot10^{20}', '=10^{4}'],
  ['2^{-120}\\cdot2^{121}', '=4'],
  ['10^{-31}\\cdot10^{31}x+x', '=3x'],
  ['F=\\frac{9\\cdot10^{9}\\cdot(1.6\\cdot10^{-19})^{2}}{(5\\cdot10^{-11})^{2}}', 'F=9.2\\cdot10^{-5}'],
]) {
  test(`a tiny power is a real number: ${title(from, to)}`, () => assert.equal(verdict(stepOf(from, to)).verdict, 'slip'));
}

// Being quiet could also mean that the check gave up, so these ask the rule itself.
for (const [from, to] of quiet['the first terms of a series']) {
  test(`knows an approximation: ${title(from, to)}`, () => {
    const work = { from: [readLine(from)], to: readLine(to) };
    assert.equal(attempt(() => isApproximation(work)), true);
  });
}

test('an earlier line and a neighbor can be part of the proof', () => {
  const { hint } = verdict(stepOf('x+2=x^{2}', 'x=3', { earlier: ['\\sqrt{x+2}=x'], beside: ['x=-1'] }));
  assert.deepEqual([hint.proof.values, hint.proof.earlier, hint.proof.beside], [{ x: '2' }, [[['2', '2']]], [[['2', '-1']]]]);
});

test('a hint gets the id it is given, for apps without a random id of their own', () => {
  const { hint } = check(stepOf('2x', '=3x'), { newId: () => 'mine' });
  assert.equal(hint.id, 'mine');
});

// ---- An iPad's JavaScript may have no crypto.randomUUID ----

/** Runs some work the way it would go without a random source, and then puts the source back. */
function withoutCrypto(work) {
  const before = Object.getOwnPropertyDescriptor(globalThis, 'crypto');
  Object.defineProperty(globalThis, 'crypto', { value: undefined, configurable: true, writable: true });
  try {
    return work();
  } finally {
    Object.defineProperty(globalThis, 'crypto', before);
  }
}

test('without any way to make an id, every check fails loudly and at the start', () => {
  const page = pageOf([['2(x-3)=10'], ['2x+6=10', [0]]]);
  // The error must not go to onError, because an app may ignore that.
  let reported = 0;
  const options = { onError: () => (reported += 1) };
  withoutCrypto(() => {
    // A slip, a right step and a step that can't be read.
    for (const [from, to] of [['2(x-3)=10', '2x+6=10'], ['2(x-3)=10', '2x-6=10'], ['2x', '=\\foo']]) {
      assert.throws(() => checkStep(stepOf(from, to), options), { name: 'MissingIdError' });
      assert.throws(() => checkStep(stepOf(from, to)), { name: 'MissingIdError' });
    }
    // Line 0 follows nothing, so nothing would be checked. The app should still hear about it.
    for (const line of page.lines) assert.throws(() => checkOnPage(page, line.id, options), { name: 'MissingIdError' });
    // Something that isn't a function can't make ids either.
    assert.throws(() => checkStep(stepOf('2x', '=3x'), { newId: 'mine' }), { name: 'MissingIdError' });
  });
  assert.equal(reported, 0);
});

test('without crypto, the ids of the caller are enough', () => {
  const page = pageOf([['2(x-3)=10'], ['2x+6=10', [0]]]);
  withoutCrypto(() => {
    assert.equal(checkStep(stepOf('2(x-3)=10', '2x+6=10'), { newId: () => 'mine' }).hint.id, 'mine');
    assert.equal(checkOnPage(page, page.lines[1].id, { newId: () => 'mine' }).hint.id, 'mine');
  });
});

test('a newId that repeats itself changes no verdict, and its ids are passed on as they are', () => {
  const newId = () => 'same';
  const [first, second] = [check(stepOf('2x', '=3x'), { newId }), check(stepOf('5x', '=6x'), { newId })];
  assert.deepEqual([first.verdict, second.verdict], ['slip', 'slip']);
  assert.deepEqual([first.hint.id, second.hint.id], ['same', 'same']);
});

test('a newId that throws is heard, instead of hiding the slip', () => {
  const newId = () => {
    throw new Error('no more ids');
  };
  assert.throws(() => checkStep(stepOf('2x', '=3x'), { newId }), /no more ids/);
  assert.equal(checkStep(stepOf('2x+x', '=3x'), { newId }).verdict, 'holds');
});

test('a newId that gives no usable id is heard at once, and is asked only once', () => {
  for (const [bad, message] of [
    [undefined, /type undefined/],
    [null, /type object/],
    ['', /empty text/],
    [7, /type number/],
    [Promise.resolve('mine'), /a promise/],
  ]) {
    let calls = 0;
    let reported = 0;
    const newId = () => {
      calls += 1;
      return bad;
    };
    const options = { newId, onError: () => (reported += 1) };
    assert.throws(() => checkStep(stepOf('2x', '=3x'), options), { name: 'InvalidIdError', message });
    assert.deepEqual([calls, reported], [1, 0]);
    // Without a slip there is no hint, so no id is asked for.
    assert.equal(checkStep(stepOf('2x+x', '=3x'), options).verdict, 'holds');
    assert.equal(calls, 1);
  }
});

test('an error thrown by onError reaches the caller', () => {
  const loud = () => {
    throw new Error('from onError');
  };
  assert.throws(() => checkStep({ from: [quote('x')], to: {} }, { onError: loud }), /from onError/);
});

// ---- One limit for the whole explanation ----

// Every number in these new lines is a power, and for an inequality each power it could have been
// is tried in full. Before there was one limit, the first took 3 to 5 seconds.
const slowToExplain = [
  ['(a+b+c+d)^{3}<(a+b+c+d)^{2}', 'a^{3}+b^{3}+c^{3}+d^{3}>(a+b+c+d)^{2}'],
  ['(x+y)^{8}<(x+y)^{7}', 'x^{8}+y^{8}>(x+y)^{7}'],
  ['(x+y)^{10}<(x+y)^{9}', 'x^{10}+y^{10}>(x+y)^{9}'],
];
for (const [from, to] of slowToExplain) {
  test(`marks a slip that is slow to explain, without a size it can't know: ${title(from, to)}`, () => {
    const start = Date.now();
    const { hint } = verdict(stepOf(from, to));
    const time = Date.now() - start;
    assert.equal(hint.fix, undefined);
    assert.equal('size' in hint, false);
    // About 0.5 seconds here. The rest is room for slower machines.
    assert.ok(time < 3000, `${time} ms`);
  });
}
test('the slowest explanation found stops in time, even where the answer is unsure', () => {
  // It took 5 to 8 seconds before there was one limit.
  const start = Date.now();
  assert.equal(verdict(stepOf('(a+b+c+d)^{3}<(a+b+c+d)^{2}', 'a^{3}+b^{3}+c^{3}+d^{3}>a^{2}+b^{2}+c^{2}+d^{2}')).verdict, 'unsure');
  assert.ok(Date.now() - start < 3000);
});

test('with fewer steps to explain it, a slip says less but nothing false', () => {
  const step = stepOf('2(x-3)=10', '2x+6=10');
  const full = check(step).hint;
  assert.deepEqual([full.reason, full.size, full.fix], ['sign', 'tiny', '2x-6=10']);
  const { hint } = check(step, { explainSteps: 0 });
  assert.deepEqual([hint.reason, hint.parts, 'size' in hint, 'fix' in hint], ['other', [], false, false]);
  // The proof doesn't depend on the explanation.
  assert.deepEqual(hint.proof, full.proof);
});

// Steps with several letters that are only quiet because the explanation finds nothing in common.
// The other quiet steps never get as far as an explanation, so a limit on it can't change them.
const quietAfterExplaining = [
  ['N+mg=\\frac{mv^{2}}{r}', 'N-mg=\\frac{mv^{2}}{r}'],
  ['F-mg=ma', 'F+mg=ma'],
  ['v^{2}=u^{2}+2as', 'v^{2}=u^{2}-2as'],
  ['y-3=2(x-1)', 'y-3=-2(x-1)'],
  ['y=(x-2)^{2}+1', 'y=(x+2)^{2}+1'],
  ['2(x+y)=10', '2(x-y)=10'],
  ['x+5=2(y+5)', 'x-5=2(y-5)'],
  ['|x-9|>y', 'x-9>y'],
  ['y=\\frac{1}{x}', 'y=x'],
  ['y=e^{x}', 'y=x'],
  ['y=|x|', 'y=x+2'],
  ['y=(x-1)^{2}', 'y=x+1'],
  ['y=x(4-x)', 'y=x'],
  ['x+y=5', 'y=2x-1'],
  ['x+y=9', 'x=2y'],
  ['a=2b+1', 'a+b=7'],
  ['3x+2y=6', 'y=x-2'],
  ['x^{2}+y^{2}=25', 'y=x+1'],
  ['2(x+y)=20', 'xy=24'],
  ['y-2=3(x-1)', 'y-2=-\\frac{1}{3}(x-1)'],
];
test('running out of steps to explain never adds a mark, and with one letter never takes one away', () => {
  for (const [from, to] of quietAfterExplaining) {
    for (const explainSteps of [0, 100]) {
      assert.equal(check(stepOf(from, to), { explainSteps }).verdict, 'unsure', `${title(from, to)} with ${explainSteps}`);
    }
  }
  // Every second slip is enough of a mix, and keeps this test short.
  for (const [i, [from, to]] of slips.entries()) {
    if (i % 2 === 1) {
      continue;
    }
    const step = stepOf(from, to);
    const full = check(step).hint;
    for (const explainSteps of [0, 100]) {
      const name = `${title(from, to)} with ${explainSteps}`;
      const answer = check(step, { explainSteps });
      if (installed) {
        assert.deepEqual(checkProblems(answer), [], name);
      }
      if (readLine(to).letters.size < 2) {
        assert.equal(answer.verdict, 'slip', name);
      }
      if (answer.verdict === 'slip') {
        // What it does say is what it would have said, or that it doesn't know.
        assert.ok([full.reason, 'other'].includes(answer.hint.reason), name);
        assert.ok([full.size, undefined].includes(answer.hint.size), name);
        // Without any steps it can't know. If each try had steps of its own, it would.
        if (explainSteps === 0) {
          assert.deepEqual([answer.hint.reason, answer.hint.size, answer.hint.fix], ['other', undefined, undefined], name);
        }
      }
    }
  }
});

test('an attempt inside another one takes its steps from the outer one', () => {
  const spendAll = () => attempt(() => spend(1000), 40);
  let rounds = 0;
  const result = attempt(() => {
    while (!isOutOfSteps()) {
      spendAll();
      rounds += 1;
      assert.ok(rounds < 100);
    }
    return 'done';
  }, 100);
  assert.deepEqual([result, rounds], ['done', 3]);
  // The next attempt starts afresh, also after an error that isn't about the math.
  assert.throws(() => attempt(() => attempt(() => null.x, 5), 5), TypeError);
  assert.equal(attempt(() => spend(90) ?? 'fine', 100), 'fine');
});

test('gives up quickly on huge work', () => {
  const start = Date.now();
  assert.equal(verdict(stepOf('(a+b+c+d+g)^{60}', '=(a+b+c+d+g)^{59}')).verdict, 'unsure');
  assert.ok(Date.now() - start < 3000);
});

// ---- Trying factors ----

/** The roots of a polynomial in x, given as { power: coefficient }, or the problem if it runs out of steps. */
const rootsWithin = (coefficients, steps) =>
  attempt(() => {
    let polynomial = new Map();
    for (const [power, c] of Object.entries(coefficients)) {
      polynomial = addPolynomials(polynomial, term(rational(BigInt(c)), power === '0' ? [] : [['x', rational(BigInt(power))]]));
    }
    const { roots, complete } = rootsOf(polynomial, 'x');
    return { complete, roots: roots.map((root) => asRational(root)).map((root) => root && `${root.n}/${root.d}`) };
  }, steps);

test('tries the factors of two numbers with many divisors in good time', () => {
  for (const line of ['83160x^{4}+x^{3}+x^{2}+x+83160=0', '83160x^{4}+x^{3}+x+1=0', 'x^{4}+x^{3}+x+83160=0']) {
    const start = Date.now();
    assert.equal(verdict(stepOf(line, 'x=2')).verdict, 'unsure');
    const time = Date.now() - start;
    // The first took 0.2 to 1.7 seconds before, and about 0.02 now.
    assert.ok(time < 300, `${line}: ${time} ms`);
  }
});
test('trying factors stops when the steps run out, and never calls half an answer complete', () => {
  // (x-2)(x-3)(83160x^2+x+1).
  const work = { 4: 83160, 3: -415799, 2: 498956, 1: 1, 0: 6 };
  assert.deepEqual(rootsWithin(work, 250000), { complete: true, roots: ['3/1', '2/1'] });
  for (const steps of [1, 5, 10, 15]) {
    assert.deepEqual(rootsWithin(work, steps), { problem: 'too-big' });
  }
  assert.deepEqual(rootsWithin({ 4: 83160, 3: 1, 2: 1, 1: 1, 0: 83160 }, 1000), { problem: 'too-big' });
});
test('finds every fraction that is a root, also 1, -1 and 0', () => {
  // (x-1)(x+1)(2x-3)(3x+2), then the same times x.
  const roots = ['1/1', '-1/1', '-2/3', '3/2'];
  assert.deepEqual(new Set(rootsWithin({ 4: 6, 3: -5, 2: -12, 1: 5, 0: 6 }).roots), new Set(roots));
  assert.deepEqual(new Set(rootsWithin({ 5: 6, 4: -5, 3: -12, 2: 5, 1: 6 }).roots), new Set([...roots, '0/1']));
  // (x-2)^3, and x^4+x+3, which has no roots at all, but that isn't known.
  assert.deepEqual(rootsWithin({ 3: 1, 2: -6, 1: 12, 0: -8 }), { complete: true, roots: ['2/1'] });
  assert.deepEqual(rootsWithin({ 4: 1, 1: 1, 0: 3 }), { complete: false, roots: [] });
});

// ---- Whole pages ----

const example = (name) => JSON.parse(readFileSync(new URL(`../../formats/examples/${name}.json`, import.meta.url), 'utf8'));
/** A page of typed lines, each [latex, numbers of the lines it follows]. */
function pageOf(lines) {
  const ids = lines.map(id);
  const typed = lines.map(([latex, follows = []], i) => ({
    id: ids[i],
    source: 'typed',
    place: { x: 0, y: i * 2000, size: 1800, color: '#1a1a1aff' },
    reading: { latex },
    follows: follows.map((n) => ({ line: ids[n] })),
  }));
  return { ...example('empty-whiteboard'), id: id(), items: ids.map((line) => ({ kind: 'line', line })), lines: typed, hints: [] };
}
function onPage(lines, n) {
  const page = pageOf(lines);
  const answer = checkLine(page, page.lines[n].id);
  if (answer.hint) {
    page.hints.push(answer.hint);
    if (installed) assert.deepEqual([pageProblems(page), proofProblems(answer.hint)], [[], []]);
  }
  return answer.verdict;
}

test('finds the lines a step rests on', () => {
  const work = [['\\sqrt{x+2}=x'], ['x+2=x^{2}', [0]], ['(x-2)(x+1)=0', [1]], ['x=2', [2]]];
  assert.notEqual(onPage(work, 3), 'slip');
  assert.equal(onPage([...work.slice(0, 3), ['x=-1', [2]]], 3), 'slip');
});
test('counts a neighbor that covers the other solution', () => {
  assert.equal(onPage([['x^{2}=4'], ['x=2', [0]]], 1), 'slip');
  assert.notEqual(onPage([['x^{2}=4'], ['x=2', [0]], ['x=-2', [0]]], 1), 'slip');
});
test('is quiet when the page gives a letter a value the step leaves out', () => {
  assert.equal(onPage([['a=5'], ['a^{2}+2a'], ['=a^{2}+3a', [1]]], 2), 'unsure');
  assert.equal(onPage([['a^{2}+2a'], ['=a^{2}+3a', [0]]], 1), 'slip');
});
test('uses the conditions of answers above', () => {
  const page = pageOf([['\\frac{x^{2}-2x}{x-2}'], ['=x', [0]], ['=2', [1]]]);
  page.lines[1].assuming = ['x-2\\ne0'];
  assert.notEqual(checkLine(page, page.lines[2].id).verdict, 'slip');
});
test('is quiet when a value worked out elsewhere on the page explains the step', () => {
  const start = [['2a=10'], ['a=5', [0]], ['a^{2}+2a']];
  assert.equal(onPage([...start, ['=a^{2}+10', [2]]], 3), 'unsure');
  assert.equal(onPage([...start, ['=a^{2}+3a', [2]]], 3), 'slip');
  assert.equal(onPage([['f(x)=x^{2}'], ['2t+6=10'], ['2t=16', [1]]], 2), 'slip');
});
test('counts a condition written anywhere on the page', () => {
  assert.equal(onPage([['x>0'], ['x^{2}=16'], ['x=4', [1]]], 2), 'unsure');
  assert.equal(onPage([['x^{2}=3x'], ['x\\ne0', [0]], ['x=3', [0]]], 2), 'unsure');
});
test('counts the other answer when it is written under this one', () => {
  assert.equal(onPage([['x^{2}=9'], ['x=3', [0]], ['x=-3', [1]]], 1), 'unsure');
});
test('counts three or more answers, one per line, and cases written as equations', () => {
  const chain = (...lines) => lines.map((latex, i) => [latex, i ? [i - 1] : []]);
  for (const work of [
    chain('x(x-1)(x+1)=0', 'x=0', 'x=1', 'x=-1'),
    chain('x(x^{2}-4)=0', 'x=0', 'x=\\pm2'),
    chain('(x+3)^{2}=16', 'x+3=4', 'x+3=-4'),
    chain('(2x-1)(3x+5)=0', '2x-1=0', '3x+5=0'),
    chain('(2x-1)(x+3)=0', '2x=1', 'x=-3'),
  ]) {
    for (const i of work.keys()) assert.notEqual(onPage(work, i), 'slip', `${work[0][0]}, line ${i}`);
  }
  assert.equal(onPage(chain('x(x-1)(x+1)=0', 'x=0', 'x=1'), 1), 'slip');
});
test('marks only the wrong one of two answers', () => {
  const work = [['(x-2)(x-3)=0'], ['x=2', [0]], ['x=-3', [0]]];
  assert.deepEqual([onPage(work, 1), onPage(work, 2)], ['unsure', 'slip']);
});
test('is quiet when an expression is factored and then set to zero', () => {
  assert.equal(onPage([['x^{2}-4'], ['=(x-2)(x+2)', [0]], ['(x-2)(x+2)=0', [1]]], 2), 'unsure');
});
test('an unexpected error gives unsure and is reported', () => {
  let seen;
  const answer = checkStep({ from: [quote('x')], to: {} }, { onError: (error) => (seen = error) });
  assert.equal(answer.verdict, 'unsure');
  assert.ok(seen instanceof TypeError);
});
test('says nothing about a first line, an unread line, a calculated line or a missing one', () => {
  const page = pageOf([['2x'], ['=3x', [0]], ['=3x', [0]], ['=3x', [0]]]);
  assert.equal(checkLine(page, page.lines[0].id).verdict, 'unsure');
  delete page.lines[1].reading;
  page.lines[2].source = 'calculated';
  page.lines[3].follows = [{ line: id(), page: id() }];
  for (const line of page.lines.slice(1)) assert.equal(checkLine(page, line.id).verdict, 'unsure');
  assert.equal(checkLine(page, id()).verdict, 'unsure');
});
test('leaves handwriting to the versions that handle misread symbols', () => {
  const page = pageOf([['2x'], ['=3x', [0]]]);
  page.lines[1].source = 'handwritten';
  assert.equal(checkLine(page, page.lines[1].id).verdict, 'unsure');
});
test('survives lines that follow each other in a circle', () => {
  const page = pageOf([['2x=4', [1]], ['x=3', [0]]]);
  assert.equal(checkLine(page, page.lines[1].id).verdict, 'unsure');
});

// A line of its own, and a slip that uses the same letter without following that line.
const definitions = [
  ['a=5', 'a^{2}+2a', '=a^{2}+3a'],
  ["y'=5", '2(y+3)', '=2y+3'],
  ['x_{n+1}=5', '2(x+3)', '=2x+3'],
  ['\\Delta=5', '2(\\Delta+3)', '=2\\Delta+3'],
  ['v_{\\max}=5', '2(v+3)', '=2v+3'],
  ['v_{1,2}=5', '2(v+3)', '=2v+3'],
  ['v_\\theta=5', '2(v+3)', '=2v+3'],
  ['v_{\\text{max}}=5', '2(v+3)', '=2v+3'],
  ['\\vec{v}=5', '2(v+3)', '=2v+3'],
  ['\\mathrm{v}=5', '2(v+3)', '=2v+3'],
  ['f(\\theta)=5', '2(f+3)', '=2f+3'],
  ['f (x)=x', '2(f+3)', '=2f+3'],
  ['f\\left(x\\right)=x', '2(f+3)', '=2f+3'],
  ['f(x,y)=x', '2(f+3)', '=2f+3'],
  ['f^{\\prime}(x)=x', '2(f+3)', '=2f+3'],
  // Is this the third a, or the one called n? Nobody can tell.
  ['n=3', '2(a_{n}+3)', '=2a_{n}+3'],
  ['n=3', '2(a_n+3)', '=2a_n+3'],
];
for (const [definition, from, to] of definitions) {
  test(`is quiet when ${definition} is on the page, for ${from}`, () => {
    assert.equal(onPage([[from], [to, [0]]], 1), 'slip');
    assert.equal(onPage([[definition], [from], [to, [1]]], 2), 'unsure');
    // Where it is written makes no difference.
    assert.equal(onPage([[from], [to, [0]], [definition]], 1), 'unsure');
  });
}

// These say nothing about a letter in the step.
const otherLines = [
  ['f(x)=x', '2(x_{f}+3)', '=2x_{f}+3'],
  ['f(x)=x', '2(x_f+3)', '=2x_f+3'],
  ['f_{1}=5', '2(x_{f}+3)', '=2x_{f}+3'],
  ['f(x)=x^{2}', '2(x+3)', '=2x+3'],
  ['a_{n}=5', '2(n+3)', '=2n+3'],
  ['\\sin(x)=1', '2(x+3)', '=2x+3'],
  ['x^{2}=9', '2(x+3)', '=2x+3'],
  ['y(y-3)=10', '3(y-2)=9', '3y-2=9'],
  ['h(h+2)=15', '3(h-2)=9', '3h-2=9'],
];
for (const [other, from, to] of otherLines) {
  test(`${other} on the page does not hide a slip in ${from}`, () => {
    assert.equal(onPage([[other], [from], [to, [1]]], 2), 'slip');
  });
}

// ---- Conditions and values, however a page writes them ----

// Each condition explains why only the positive answer is kept.
const positive = [
  ['x>0', 'x'],
  ['\\Delta>0', '\\Delta'],
  ['\\Omega>0', '\\Omega'],
  ['x_{1}>0', 'x_{1}'],
  ['0<x', 'x'],
  ['0\\le x', 'x'],
  ['x\\,>0', 'x'],
  ['\\text{Let }x>0', 'x'],
  ['\\text{where }x>0', 'x'],
  ['x>0\\text{ m}', 'x'],
  ['0<x<5', 'x'],
  ['5>x>0', 'x'],
  ['(x>0)', 'x'],
  ['x,y>0', 'x'],
  ['y,x>0', 'x'],
  ['y=3,x>0', 'x'],
  ['x>0\\text{ and }y>0', 'x'],
  ['x\\geqslant0', 'x'],
  ['x\\gt0', 'x'],
  ['x\\neq-2', 'x'],
  ['x\\not=-2', 'x'],
  ['x+2\\ne0', 'x'],
  ['x+1>0', 'x'],
  ['x\\in(0,5)', 'x'],
  ['x>y,y>0', 'x'],
  ['\\begin{cases}x>0\\\\y>0\\end{cases}', 'x'],
  // A condition on what a function gives. The checker can't read it, so it can't rule it out.
  ['f(x)>0', 'f'],
];
for (const [condition, letter] of positive) {
  test(`counts ${condition} on the page`, () => {
    const work = [[`${letter}^{2}=4`], [`${letter}=2`, [0]]];
    assert.equal(onPage(work, 1), 'slip');
    assert.equal(onPage([...work, [condition]], 1), 'unsure');
    assert.equal(onPage([[condition], [work[0][0]], [work[1][0], [1]]], 2), 'unsure');
  });
}

// The letter isn't in the step, or the condition doesn't explain it.
const noExcuse = [
  ['\\Delta>0', 'x'], ['0<y', 'x'], ['0<y<5', 'x'], ['\\text{Let }y>0', 'x'], ['y,z>0', 'x'], ['y\\ne0', 'x'],
  // f(x) is positive, but x may be anything.
  ['f(x)>0', 'x'],
  // Another x, and only a label.
  ['x_{2}>0', 'x_{1}'], ['n>0', 'x_{n}'], ['n>0', 'x_n'],
  // The answer left out, -2, is allowed too.
  ['x\\ne0', 'x'], ['x\\neq0', 'x'], ['x>-5', 'x'], ['-5<x<5', 'x'], ['x+2>-9', 'x'],
  // This rules nothing out.
  ['x\\in\\mathbb{R}', 'x'],
];
for (const [condition, letter] of noExcuse) {
  test(`${condition} on the page does not hide a slip in ${letter}`, () => {
    assert.equal(onPage([[condition], [`${letter}^{2}=4`], [`${letter}=2`, [1]]], 2), 'slip');
  });
}
test('a condition hides nothing that it does not explain', () => {
  for (const [condition] of positive.filter(([condition, letter]) => letter === 'x' && !condition.includes('\\in'))) {
    assert.equal(onPage([[condition], ['2(x+3)'], ['=2x+3', [1]]], 2), 'slip', condition);
  }
});
// Each number in the list is ruled out, also with the word or.
for (const condition of ['x\\neq\\pm2', 'x\\neq2,-2', 'x\\neq0,-2', 'x\\ne2\\text{ or }-2', 'x\\ne2\\text{ or }x\\ne-2', 'x\\ne2\\lor x\\ne-2', 'x\\ne2\\text{ and }-2', 'x\\ne\\mp2', 'x\\ne-2,2,7']) {
  test(`counts every number of ${condition}`, () => {
    assert.equal(onPage([['(x-3)(x+2)=0'], ['x=3', [0]]], 1), 'slip');
    assert.equal(onPage([[condition], ['(x-3)(x+2)=0'], ['x=3', [1]]], 2), 'unsure');
    assert.equal(onPage([[condition], ['(x-3)(x+2)=0'], ['x=4', [1]]], 2), 'slip');
  });
}
test('two numbers that are ruled out count together', () => {
  const work = [['(r-1)(r+2)(r-3)=0'], ['r=-2', [0]]];
  assert.equal(onPage([...work, ['r\\ne1']], 1), 'slip');
  for (const condition of ['r\\ne1,3', 'r\\ne1\\text{ or }r\\ne3', 'r\\ne1,r\\ne3']) {
    assert.equal(onPage([...work, [condition]], 1), 'unsure', condition);
  }
});
test('two conditions on a page count together', () => {
  const work = [['(x+1)(x-2)(x-6)=0'], ['x=2', [0]]];
  assert.equal(onPage(work, 1), 'slip');
  assert.equal(onPage([...work, ['x>0']], 1), 'slip');
  assert.equal(onPage([...work, ['x<5']], 1), 'slip');
  assert.equal(onPage([...work, ['x>0'], ['x<5']], 1), 'unsure');
  assert.equal(onPage([...work, ['x>0,x<5']], 1), 'unsure');
  // Here one of the two is enough, so each counts alone.
  assert.equal(onPage([...work, ['x>0\\lor x<5']], 1), 'slip');
});

// The value of a, written in other ways than a=5.
const values = [
  '5=a', '2+3=a', 'b=3,a=5', 'a=5,b=3', 'a=5;b=3', 'b=3\\text{ and }a=5', 'b=a=5', '\\begin{cases}a=5\\\\b=3\\end{cases}', '\\begin{cases}b=3\\\\5=a\\end{cases}',
  'a=\\pm5', 'a=\\pm2', 'a=2\\lor a=5', 'a=5\\text{ or }a=2', 'a=5,2', 'a\\approx5', '5\\approx a', 'a:=5', 'a=5\\text{ m}', '\\text{Let }b=3,a=5', '2a=10\\Rightarrow a=5', '(a=5)',
];
for (const value of values) {
  test(`is quiet when ${value} is on the page`, () => {
    assert.equal(onPage([['a^{2}+2a'], ['=a^{2}+3a', [0]]], 1), 'slip');
    assert.equal(onPage([[value], ['a^{2}+2a'], ['=a^{2}+3a', [1]]], 2), 'unsure');
    assert.equal(onPage([['a^{2}+2a'], ['=a^{2}+3a', [0]], [value]], 1), 'unsure');
    assert.equal(onPage([[value], ['2(x+3)'], ['=2x+3', [1]]], 2), 'slip');
  });
}
test('a value worked out elsewhere counts, however it is written', () => {
  for (const value of values.filter((value) => value.includes('5') && value !== 'b=a=5')) {
    const start = [['20=4a'], [value, [0]], ['a^{2}+2a']];
    assert.equal(onPage([...start, ['=a^{2}+10', [2]]], 3), 'unsure', value);
    assert.equal(onPage([...start, ['=a^{2}+3a+1', [2]]], 3), 'slip', value);
  }
});
test('an equation to solve gives no value', () => {
  for (const equation of ['x+6=2x', '9=x^{2}', '\\sqrt{x+2}=x', '10=y(y-3)', '\\begin{cases}x+y=5\\\\x-y=1\\end{cases}']) {
    assert.equal(onPage([[equation], ['2(x+3)'], ['=2x+3', [1]]], 2), 'slip', equation);
  }
});

test('on 2,000 made-up pages with definitions, the page format accepts every hint', () => {
  // The same pages every time, so that a failure can be repeated.
  let seed = 17;
  const pick = (list) => {
    seed = (seed * 48271) % 2147483647;
    return list[seed % list.length];
  };
  const letters = ['x', 'f', 'n', '\\Delta'];
  const below = ['', '', '_1', '_{1}', '_{n}', '_n', '_f', '_{f}', '_{12}', '_{max}', '_{na}'];
  const moreBelow = [...below, '_{n+1}', '_{\\max}', '_{1,2}', '_\\theta', '_{\\text{if}}', '_{\\text{max}}'];
  const dressed = [(l) => l, (l) => l, (l) => l, (l) => `\\vec{${l}}`, (l) => `\\mathrm{${l}}`, () => '\\sin', () => '2x', () => 'x^{2}'];
  const after = ['', '', '', "'", '^{\\prime}', '(x)', ' (x)', '(\\theta)', "'(x)", '^{\\prime}(x)', '(x,y)', '\\left(x\\right)', '(2)', '(x+1)'];
  const slipsIn = [
    (l) => [`2(${l}+3)`, `=2${l}+3`],
    (l) => [`2(${l}-3)=10`, `2${l}+6=10`],
    (l) => [`3${l}-15=8`, `3${l}=8-15`],
  ];
  const seen = { slip: 0, unsure: 0 };
  for (let i = 0; i < 2000; i++) {
    const [from, to] = pick(slipsIn)(`${pick(letters)}${pick(below)}`);
    const lines = [[from], [to, [0]]];
    const count = pick([1, 1, 2, 3]);
    for (let n = 0; n < count; n++) {
      const name = `${pick(dressed)(pick(letters))}${pick(moreBelow)}${pick(after)}`;
      const other = pick(['5', '5', '-2', 'x', '2x+1']);
      const written = [`${name}=${other}`, `${name}=${other}`, `${other}=${name}`, `z=1,${name}=${other}`, `${name}\\approx${other}`, `${name}=\\pm${other}`, `0<${name}`, `\\text{Let }${name}>0`];
      lines.push([pick(written)]);
    }
    const page = pageOf(lines);
    const answer = checkLine(page, page.lines[1].id);
    seen[answer.verdict] += 1;
    if (installed && answer.hint) {
      page.hints.push(answer.hint);
      assert.deepEqual(pageProblems(page), [], JSON.stringify(lines));
    }
  }
  assert.ok(seen.slip > 400 && seen.unsure > 400, JSON.stringify(seen));
});

// ---- Correct work that a reviewer, thinking like a student, found marked ----

// Each case is a page, and the line on it that got a mark.
const found = [
  ['the next case, after one was worked out', [
    [3, [['(3x-1)(2x+5)=0'], ['3x-1=0', [0]], ['3x=1', [1]], ['2x+5=0', [2]]]],
    [4, [['2x^{2}-7x+3=0'], ['(2x-1)(x-3)=0', [0]], ['2x-1=0', [1]], ['2x=1', [2]], ['x-3=0', [3]]]],
    [4, [['3r^{2}+5r-2=0'], ['(3r-1)(r+2)=0', [0]], ['3r-1=0', [1]], ['3r=1', [2]], ['r=-2', [3]]]],
    [3, [['(x^{2}-4)(x-3)=0'], ['x^{2}-4=0', [0]], ['(x-2)(x+2)=0', [1]], ['x-3=0', [2]]]],
    [3, [['(1-\\lambda)(\\lambda^{2}-4)=0'], ['\\lambda^{2}-4=0', [0]], ['\\lambda^{2}=4', [1]], ['1-\\lambda=0', [2]]]],
    [3, [['x(x^{2}+2x-3)=0'], ['x^{2}+2x-3=0', [0]], ['(x+3)(x-1)=0', [1]], ['x=0', [2]]]],
    [3, [['(x-y)(x+y)=0'], ['x-y=0', [0]], ['x=y', [1]], ['x+y=0', [2]]]],
    [3, [['\\left|3x+1\\right|=4'], ['3x+1=4', [0]], ['3x=3', [1]], ['-3x-1=4', [2]]]],
    [3, [['(2x-1)^{2}=9'], ['2x-1=3', [0]], ['2x=4', [1]], ['2x-1=-3', [2]]]],
    [4, [['x^{2}+6x+1=0'], ['(x+3)^{2}=8', [0]], ['x+3=\\sqrt{8}', [1]], ['x=-3+\\sqrt{8}', [2]], ['x+3=-\\sqrt{8}', [3]]]],
    [3, [['\\left|x-1\\right|=\\left|2x+3\\right|'], ['x-1=2x+3', [0]], ['-4=x', [1]], ['x-1=-(2x+3)', [2]]]],
    [3, [['\\left|x^{2}-5\\right|=4'], ['x^{2}-5=4', [0]], ['x^{2}=9', [1]], ['x^{2}-5=-4', [2]]]],
    [3, [['4^{x}-5\\cdot2^{x}+4=0'], ['(2^{x}-1)(2^{x}-4)=0', [0]], ['2^{x}=1', [1]], ['2^{x}=4', [2]]]],
    [3, [['4^{x}-5\\cdot2^{x}+4=0'], ['(2^{x}-1)(2^{x}-4)=0', [0]], ['2^{x}-1=0', [1]], ['2^{x}-4=0', [2]]]],
  ]],
  ['the other answer has words or more beside it', [
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1\\text{ (reject)}', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1\\text{ no}', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1\\text{ is not valid}', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\text{or }x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\text{and }x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\lor x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x_{2}=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=5,-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\therefore x=5,-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1,\\ y=3', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1\\Rightarrow y=3', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\text{At }x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-1:', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\Rightarrow x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=5\\text{ or }x=-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\left(-1,3\\right)', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\left\\{5,-1\\right\\}', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['-1', [1]]]],
    [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x+1=0'], ['x=-1', [2]]]],
    [1, [['t^{2}-4t-5=0'], ['t=5', [0]], ['\\text{reject }t=-1', [1]]]],
  ]],
  ['words say why an answer is left out', [
    [2, [['\\text{time can\'t be negative}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['\\text{Let }t\\text{ be the time}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['t\\text{ is positive}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['t\\text{ in seconds}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['\\text{length}>0'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['\\text{take positive root}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['t\\nless 0'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [1, [['t^{2}-4t-5=0'], ['t=5', [0]], ['\\text{as }t\\text{ must be positive}', [1]]]],
  ]],
  ['a root or logarithm rules an answer out', [
    [2, [['y=\\sqrt{t}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['x=\\ln(t)'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
    [2, [['s=5\\sqrt{t}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
  ]],
  ['an expression is set to zero at the end of the line', [
    [1, [['x^{2}-4'], ['=(x-2)(x+2)=0', [0]]]],
    [1, [['(1-\\lambda)(2-\\lambda)-6'], ['=\\lambda^{2}-3\\lambda-4=0', [0]]]],
    [2, [['(1-\\lambda)(2-\\lambda)-6'], ['=\\lambda^{2}-3\\lambda-4', [0]], ['=(\\lambda-4)(\\lambda+1)=0', [1]]]],
    [1, [['x^{2}-4'], ['=x^{2}-4=0', [0]]]],
  ]],
  ['another equation on the page was put in', [
    [3, [['P^{2}=P'], ['(I-P)^{2}'], ['=I-2P+P^{2}', [1]], ['=I-P', [2]]]],
    [3, [['A^{2}=A'], ['(I+A)^{2}'], ['=I+2A+A^{2}', [1]], ['=I+3A', [2]]]],
    [2, [['A^{2}=3A-2I'], ['A^{3}'], ['=3A^{2}-2A', [1]]]],
    [2, [['AB=I'], ['ABA+B'], ['=A+B', [1]]]],
    [3, [['x^{2}=x+1'], ['x^{3}'], ['=x\\cdot x^{2}', [1]], ['=x(x+1)', [2]]]],
    [4, [['m^{2}=m+2'], ['m^{3}'], ['=m(m+2)', [1]], ['=m^{2}+2m', [2]], ['=3m+2', [3]]]],
    [2, [['\\lambda^{2}=\\lambda+1'], ['\\lambda^{3}'], ['=\\lambda^{2}+\\lambda', [1]]]],
    [2, [['x^{3}=x+1'], ['x^{4}'], ['=x^{2}+x', [1]]]],
    [2, [['x+y=5'], ['(x+y)^{2}-2xy'], ['=25-2xy', [1]]]],
    [2, [['x^{2}+y^{2}=1'], ['x^{2}+y^{2}+xy'], ['=1+xy', [1]]]],
    [3, [['a+b=5'], ['\\frac{1}{a}+\\frac{1}{b}'], ['=\\frac{a+b}{ab}', [1]], ['=\\frac{5}{ab}', [2]]]],
    [3, [['ab=1'], ['(a+b)^{2}'], ['=a^{2}+2ab+b^{2}', [1]], ['=a^{2}+b^{2}+2', [2]]]],
    [2, [['\\frac{r}{h}=\\frac{1}{2}'], ['\\frac{r}{h}+rh'], ['=\\frac{1}{2}+rh', [1]]]],
    [2, [['p+q=1'], ['np(1-p)+q'], ['=npq+q', [1]]]],
    [3, [['\\alpha+\\beta=3'], ['\\alpha^{2}+\\beta^{2}'], ['=(\\alpha+\\beta)^{2}-2\\alpha\\beta', [1]], ['=9-2\\alpha\\beta', [2]]]],
    [2, [['a+2b=0'], ['a+2b+ab'], ['=ab', [1]]]],
    [2, [['s^{2}+c^{2}=1'], ['1-s^{2}+sc'], ['=c^{2}+sc', [1]]]],
    [2, [['x^{2}=4'], ['x^{3}+x'], ['=4x+x', [1]]]],
    [2, [['2x=6'], ['2x+1'], ['=7', [1]]]],
    [2, [['x-3=0'], ['(x-3)(x+4)+2'], ['=2', [1]]]],
    [2, [['xy=0'], ['(x+y)^{2}'], ['=x^{2}+y^{2}', [1]]]],
  ]],
  ['a constant called A or D takes in a sign or a number', [
    [1, [['-\\frac{1}{y}=x+A'], ['\\frac{1}{y}=-x+A', [0]]]],
    [1, [['-\\frac{1}{y}=x+D'], ['y=\\frac{1}{D-x}', [0]]]],
    [2, [['1-2y=Ae^{-2x}'], ['2y=1-Ae^{-2x}', [0]], ['y=\\frac{1}{2}+Ae^{-2x}', [1]]]],
    [1, [['1-2y=Ae^{-2x}'], ['y=\\frac{1}{2}-Ae^{-2x}', [0]]]],
    [1, [['20-T=Ae^{-t}'], ['T=20+Ae^{-t}', [0]]]],
    [1, [['10-2I=Ae^{-4t}'], ['I=5+Ae^{-4t}', [0]]]],
    [1, [['-y=x+D'], ['y=-x+D', [0]]]],
    [1, [['c-xy=0'], ['c=-xy', [0]]]],
  ]],
  ['an absolute value or root, right between two numbers', [
    [1, [['\\left|x+3\\right|'], ['=-x-3', [0]]]],
    [1, [['\\sqrt{(x+5)^{2}}'], ['=-(x+5)', [0]]]],
    [1, [['\\frac{\\left|x+3\\right|}{x+3}'], ['=\\frac{-(x+3)}{x+3}', [0]]]],
    [1, [['\\frac{\\left|x+3\\right|}{x^{2}-9}'], ['=\\frac{-(x+3)}{(x-3)(x+3)}', [0]]]],
    [1, [['\\left|x^{2}-5x+6\\right|'], ['=-(x^{2}-5x+6)', [0]]]],
    [1, [['\\left|x-2\\right|+\\left|x-5\\right|'], ['=x-2+5-x', [0]]]],
    [1, [['\\left|x+4\\right|-\\left|x\\right|'], ['=x+4+x', [0]]]],
    [1, [['\\left|\\left|x\\right|-2\\right|'], ['=-x-2', [0]]]],
    [1, [['\\left|\\left|x\\right|-5\\right|'], ['=-x-5', [0]]]],
    [1, [['\\left|\\left|x\\right|-10\\right|'], ['=-x-10', [0]]]],
    [1, [['y=\\left|x+3\\right|'], ['=-x-3', [0]]]],
    [1, [['y=\\left|x+3\\right|'], ['y=-x-3', [0]]]],
    [1, [['\\left|x\\right|+\\left|y\\right|'], ['=x-y', [0]]]],
    [1, [['\\left|xy\\right|'], ['=-xy', [0]]]],
    [1, [['\\sqrt{x^{2}y}'], ['=-x\\sqrt{y}', [0]]]],
    [1, [['mv^{2}=kx^{2}'], ['v=-x\\sqrt{\\frac{k}{m}}', [0]]]],
  ]],
  ['working in cases, where a case may have no answer', [
    [2, [['x\\ge3'], ['\\left|x-3\\right|=2x'], ['x-3=2x', [1]]]],
    [2, [['\\text{Case 1: }x\\ge3'], ['\\left|x-3\\right|=2x'], ['x-3=2x', [1]]]],
    [2, [['x\\ge0'], ['\\left|x\\right|=2x+3'], ['x=2x+3', [1]]]],
    [2, [['x>0'], ['x\\left|x\\right|=-4'], ['x^{2}=-4', [1]]]],
    [2, [['x>0'], ['\\sqrt{x^{2}}=3x+8'], ['x=3x+8', [1]]]],
    [3, [['x\\ge3'], ['x<3'], ['\\left|x-3\\right|=2x'], ['x-3=2x', [2]]]],
  ]],
  ['two ranges, of which one is enough', [
    [2, [['x<-2,\\ x>2'], ['2x^{2}-5x-3=0'], ['x=3', [1]]]],
    [2, [['x<-2\\text{ and }x>2'], ['2x^{2}-5x-3=0'], ['x=3', [1]]]],
    [2, [['x<-2\\quad x>2'], ['2x^{2}-5x-3=0'], ['x=3', [1]]]],
    [2, [['x<-2,\\ x>2'], ['(x-3)(x+5)(x-1)=0'], ['x=3\\lor x=-5', [1]]]],
  ]],
  ['conditions count together where they can', [
    [4, [['x>0'], ['x<5'], ['x<0'], ['(x+1)(x-2)(x-6)=0'], ['x=2', [3]]]],
    [4, [['x>0'], ['x<5'], ['x>9'], ['(x+1)(x-2)(x-6)=0'], ['x=2', [3]]]],
    [4, [['x>0'], ['y>0'], ['y<-9'], ['\\sqrt{x^{2}y^{2}}'], ['=xy', [3]]]],
  ]],
  ['a condition on x counts for x_1', [
    [2, [['x>0'], ['x_{1}^{2}=4'], ['x_{1}=2', [1]]]],
    [2, [['t\\ge0'], ['t_{1}^{2}=4'], ['t_{1}=2', [1]]]],
    [2, [['v>0'], ['v_0^{2}=4'], ['v_0=2', [1]]]],
    [3, [['x>0'], ['x<5'], ['(x_{1}+1)(x_{1}-2)(x_{1}-6)=0'], ['x_{1}=2', [2]]]],
  ]],
  ['a condition written in another way', [
    [2, [['x>0\\ y>0'], ['x^{2}=4'], ['x=2', [1]]]],
    [2, [['x>0\\ y>0'], ['y^{2}=4'], ['y=2', [1]]]],
    [2, [['x>1,000'], ['(x-500)(x-2000)=0'], ['x=2000', [1]]]],
    [2, [['x>2,5'], ['(x-2)(x-3)=0'], ['x=3', [1]]]],
    [2, [['x\\in(0,5)'], ['x^{2}=4'], ['x=2', [1]]]],
    [2, [['x\\in\\left[0,\\infty\\right)'], ['x^{2}=4'], ['x=2', [1]]]],
    [2, [['x\\in(0,5)\\cup(7,9)'], ['x^{2}=4'], ['x=2', [1]]]],
    [2, [['x\\notin\\{1\\}'], ['(x-1)(x-3)=0'], ['x=3', [1]]]],
    [2, [['x\\gg1'], ['(x-1)(x-3)=0'], ['x=3', [1]]]],
    [2, [['n\\in\\mathbb{Z}'], ['2n^{2}-5n-3=0'], ['n=3', [1]]]],
    [2, [['n\\in\\mathbb{N}'], ['n^{2}=4'], ['n=2', [1]]]],
  ]],
  ['a constant of integration that turns around where it stands', [
    [1, [['\\frac{1}{y}=-x-A'], ['\\frac{1}{y}=A-x', [0]]]],
    [1, [['2y=-x-A'], ['y=-\\frac{x}{2}-A', [0]]]],
    [1, [['y=-2(x+B)'], ['y=-2x+B', [0]]]],
  ]],
  ['half goes up', [
    [1, [['15\\cdot9'], ['=140', [0]]]],
    [1, [['-15\\cdot9'], ['=-140', [0]]]],
  ]],
  ['a limit or an interval says where x is', [
    [2, [['x\\to-4^{-}'], ['\\left|x+4\\right|'], ['=-(x+4)', [1]]]],
    [2, [['x\\to-\\infty'], ['\\left|x+4\\right|'], ['=-(x+4)', [1]]]],
    [2, [['\\left[2,3\\right]'], ['\\left|x^{2}-5x+6\\right|'], ['=-(x^{2}-5x+6)', [1]]]],
  ]],
  ['the same angle, a full turn further', [
    [1, [['-\\frac{\\pi}{4}'], ['=\\frac{7\\pi}{4}', [0]]]],
    [1, [['\\theta=-\\frac{\\pi}{4}'], ['=\\frac{7\\pi}{4}', [0]]]],
    [1, [['\\frac{9\\pi}{4}'], ['=\\frac{\\pi}{4}', [0]]]],
    [1, [['-45'], ['=315', [0]]]],
    [1, [['2x=-\\frac{\\pi}{3}+2\\pi n'], ['2x=\\frac{5\\pi}{3}+2\\pi n', [0]]]],
    [1, [['2\\theta=\\frac{\\pi}{2}'], ['2\\theta=\\frac{5\\pi}{2}', [0]]]],
  ]],
  ['degrees to radians', [
    [1, [['60'], ['=\\frac{\\pi}{3}', [0]]]],
  ]],
  ['an approximation inside an equation', [
    [1, [['\\frac{1}{(1-x)^{2}}=1.02'], ['1+2x=1.02', [0]]]],
    [1, [['\\frac{F}{m}=\\frac{k}{(1-x)^{2}}'], ['F=mk(1+2x)', [0]]]],
    [1, [['\\frac{F}{m}=k(e^{x}-1)'], ['F=mkx', [0]]]],
    [1, [['ma=\\frac{k}{(1-x)^{2}}-k'], ['a=\\frac{2kx}{m}', [0]]]],
    [1, [['ma=k(1+x)^{5}-k'], ['a=\\frac{5kx}{m}', [0]]]],
    [1, [['\\frac{y}{k}=e^{-x}'], ['y=k(1-x)', [0]]]],
    [1, [['\\frac{g}{G}=\\frac{M}{(R+h)^{2}}'], ['g=\\frac{GM}{R^{2}}\\left(1-\\frac{2h}{R}\\right)', [0]]]],
    [1, [['2y=\\frac{1}{r-d}-\\frac{1}{r+d}'], ['y=\\frac{d}{r^{2}}', [0]]]],
    [1, [['\\frac{x(0.1+x)}{0.1-x}=0.00002'], ['x=0.00002', [0]]]],
  ]],
  ['the first terms of the series for e', [
    [1, [['e'], ['=1+1+\\frac{1}{2}', [0]]]],
    [1, [['e^{2}'], ['=1+2+\\frac{4}{2}+\\frac{8}{6}', [0]]]],
  ]],
  ['a whole number, rounded', [
    [1, [['1234'], ['=1230', [0]]]],
    [1, [['37\\cdot 41'], ['=1520', [0]]]],
    [1, [['25\\cdot 25'], ['=630', [0]]]],
    [1, [['147'], ['=150', [0]]]],
    [1, [['F=25\\cdot 25'], ['F=630', [0]]]],
    [1, [['2F=1250'], ['F=630', [0]]]],
  ]],
  ['a second condition, not a consequence', [
    [1, [['2x+1>5'], ['3x-2<10', [0]]]],
    [1, [['2x+5\\geq 1'], ['9-x\\geq 2', [0]]]],
    [1, [['4x-1>3'], ['x+2<9', [0]]]],
  ]],
];
for (const [why, cases] of found) {
  for (const [at, lines] of cases) {
    test(`quiet, ${why}: ${lines.map(([latex]) => latex).join('  |  ')}`, () => {
      for (const i of lines.keys()) {
        assert.notEqual(onPage(lines, i), 'slip', `line ${i}, found at ${at}`);
      }
    });
  }
}

// Close to the cases above, but wrong.
const stillSlips = [
  // This is no answer of a line further up.
  [3, [['(3x-1)(2x+5)=0'], ['3x-1=0', [0]], ['3x=1', [1]], ['2x-5=0', [2]]]],
  // The other answer is missing, or what is beside it isn't one.
  [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['x=-2\\text{ m}', [1]]]],
  [1, [['x^{2}-4x-5=0'], ['x=5', [0]], ['\\left(5,3\\right)', [1]]]],
  [1, [['x(x-1)(x+1)=0'], ['x=0', [0]], ['x=1\\text{ or}', [1]]]],
  [2, [['\\text{Solve for }t'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
  [2, [['\\text{Question 3}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
  // Words excuse a missing answer, not a wrong one.
  [2, [['\\text{time can\'t be negative}'], ['t^{2}-4t-5=0'], ['t=6', [1]]]],
  [2, [['y=\\sqrt{t+5}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
  [1, [['(1-\\lambda)(2-\\lambda)-6'], ['=\\lambda^{2}-3\\lambda+4=0', [0]]]],
  [1, [['x^{2}-4'], ['=(x-2)(x+2)=1', [0]]]],
  [2, [['x^{2}=x+1'], ['x^{3}'], ['=x(x-1)', [1]]]],
  [2, [['a+b=5'], ['\\frac{1}{a}+\\frac{1}{b}'], ['=\\frac{6}{ab}', [1]]]],
  [1, [['20-T=Ae^{-t}'], ['T=-20+Ae^{-t}', [0]]]],
  [1, [['1-2y=Ae^{-2x}'], ['y=1-Ae^{-2x}', [0]]]],
  [1, [['\\left|x+3\\right|'], ['=-x+3', [0]]]],
  [1, [['\\left|x^{2}-5x+6\\right|'], ['=x^{2}-5x-6', [0]]]],
  [1, [['\\left|x-2\\right|+\\left|x-5\\right|'], ['=x+2+5-x', [0]]]],
  [1, [['\\sqrt{x^{2}y}'], ['=-xy', [0]]]],
  [1, [['-\\frac{\\pi}{4}'], ['=\\frac{3\\pi}{4}', [0]]]],
  [1, [['60'], ['=\\frac{\\pi}{4}', [0]]]],
  [1, [['\\frac{F}{m}=\\frac{k}{(1-x)^{2}}'], ['F=mk(1-2x)', [0]]]],
  [1, [['\\frac{1}{(1-x)^{2}}=1.02'], ['1-2x=1.02', [0]]]],
  [1, [['\\frac{y}{k}=e^{-x}'], ['y=k(1+x)', [0]]]],
  [1, [['e'], ['=1+1+\\frac{1}{3}', [0]]]],
  [1, [['37\\cdot 41'], ['=1540', [0]]]],
  [1, [['37\\cdot 41'], ['=1510', [0]]]],
  [1, [['98'], ['=100', [0]]]],
  [1, [['2x+4>6'], ['x+2>5', [0]]]],
  [1, [['2x+1>5'], ['2x-1>5', [0]]]],
  [1, [['2x+1>5'], ['2x>6', [0]]]],
  // 180 was there already, so nobody rounded to it.
  [1, [['x+47+68=180'], ['x+116=180', [0]]]],
  [1, [['2(x+2)+x=180'], ['2x+2+x=180', [0]]]],
  [1, [['x-2=250'], ['x+2=250', [0]]]],
  // An area or a volume isn't an angle.
  [1, [['A=\\pi\\cdot4^{2}'], ['A=8\\pi', [0]]]],
  [1, [['V=9\\pi-4\\pi'], ['V=13\\pi', [0]]]],
  [1, [['C=2\\pi\\cdot2'], ['C=2\\pi', [0]]]],
  [1, [['V=3\\pi-\\pi'], ['V=4\\pi', [0]]]],
  // Multiplied by -3, with one wrong sign.
  [1, [['-\\frac{x}{3}+2<5'], ['x-6<-15', [0]]]],
  [1, [['\\frac{x}{7}-2<5'], ['x+14<35', [0]]]],
  // What else is on the page has nothing to do with these.
  [2, [['0<x<10'], ['x+7=13'], ['x=10', [1]]]],
  [2, [['2p+3>5'], ['9p=4p+10'], ['13p=10', [1]]]],
  // No number meets both conditions, so they belong to two problems or two cases.
  [3, [['x>0'], ['x<0'], ['2(x+3)'], ['=2x+3', [2]]]],
  [3, [['x\\ge0'], ['x<0'], ['2(x+3)'], ['=2x+3', [2]]]],
  [3, [['x>3'], ['x<1'], ['2(x+3)'], ['=2x+3', [2]]]],
  [3, [['\\text{Case 1: }x>0'], ['\\text{Case 2: }x<0'], ['2(x+3)'], ['=2x+3', [2]]]],
  [5, [['2x>6'], ['x>3', [0]], ['4x<4'], ['x<1', [2]], ['2(x+3)'], ['=2x+3', [4]]]],
  [3, [['x>y'], ['y>x'], ['2(x+3y)'], ['=2x+3y', [2]]]],
  [4, [['x>0'], ['y>0'], ['y<0'], ['2(x+3y)'], ['=2x+3y', [3]]]],
  // Both are only true for 0, and nobody means that by two cases.
  [3, [['x\\ge0'], ['x\\le0'], ['(x+3)^{2}'], ['=x^{2}+9', [2]]]],
  // What kind of number a letter is explains a missing answer at most, and here none is missing.
  [2, [['n\\in\\mathbb{Z}'], ['2(n+3)'], ['=2n+3', [1]]]],
  [2, [['n\\in\\mathbb{N}'], ['n+7=9'], ['n=16', [1]]]],
  [2, [['n\\in\\mathbb{Z}'], ['n^{2}=4'], ['n=2', [1]]]],
  [2, [['x\\in[0,1]'], ['2(x+3)'], ['=2x+3', [1]]]],
  [2, [['x\\in(-5,5)'], ['x^{2}=4'], ['x=2', [1]]]],
  [2, [['x>1,000'], ['2(x+3)'], ['=2x+3', [1]]]],
  [2, [['x\\text{-intercepts}'], ['x^{2}-4=0'], ['x=2', [1]]]],
  [2, [['x\\text{ increases}'], ['x^{2}-4=0'], ['x=2', [1]]]],
  [2, [['x_{2}>0'], ['x_{1}^{2}=4'], ['x_{1}=2', [1]]]],
  [2, [['x>0'], ['2(x_{1}+3)'], ['=2x_{1}+3', [1]]]],
  // 135 rounds to 140, never to 130.
  [1, [['15\\cdot9'], ['=130', [0]]]],
  [1, [['x+20=155'], ['x=130', [0]]]],
  [1, [['-15\\cdot9'], ['=-130', [0]]]],
  // Only the number in front of the letter is wrong.
  [1, [['4x+8<20'], ['2x+2<5', [0]]]],
  [1, [['\\frac{2x}{3}+4<6'], ['6x+12<18', [0]]]],
  [1, [['6x-4>10'], ['2x-2>5', [0]]]],
  // Right only where x and y are the same, which is no region.
  [1, [['\\sqrt{x^{2}-y^{2}}'], ['=x-y', [0]]]],
  [1, [['\\left|x-y\\right|'], ['=2\\left|x-y\\right|', [0]]]],
  [1, [['\\sqrt{4x-4y}'], ['=4\\sqrt{x-y}', [0]]]],
  [1, [['\\left|a-b\\right|'], ['=-\\left|b-a\\right|', [0]]]],
  [2, [['x-3=0'], ['(x-3)^{2}'], ['=x^{2}-9', [1]]]],
  [2, [['x+1=0'], ['2(x+3)'], ['=x+5', [1]]]],
  [2, [['\\text{Find the value of }t\\text{.}'], ['t^{2}-4t-5=0'], ['t=5', [1]]]],
  // The other answer of the first line, but reached with a wrong sign.
  [3, [['x^{2}-9=0'], ['2x-6=0', [0]], ['2x=6', [1]], ['x=-3', [2]]]],
  // A is what the writer looks for here, not a constant.
  [1, [['A-vt=0'], ['A=-vt', [0]]]],
  [1, [['y-B=8x'], ['y=8x-B', [0]]]],
  [1, [['y-A=2x'], ['y=2x-A', [0]]]],
  [1, [['y=2x-B'], ['y-B=2x', [0]]]],
  [1, [['y=-2x+B'], ['y+B=-2x', [0]]]],
  [1, [['3x-A=y'], ['3x=y-A', [0]]]],
  [1, [['2x-A=3y'], ['2x=3y-A', [0]]]],
  [1, [['y=2x-B'], ['x=\\frac{y-B}{2}', [0]]]],
  [1, [['2(x-A)=y'], ['2x-A=y', [0]]]],
  [1, [['y=\\frac{x-A}{3}'], ['y=\\frac{x}{3}-A', [0]]]],
];
for (const [at, lines] of stillSlips) {
  test(`still a slip: ${lines.map(([latex]) => latex).join('  |  ')}`, () => assert.equal(onPage(lines, at), 'slip'));
}

// Each condition on a page gives another reading of the step, and for this step each one is a lot of work.
const heavyStep = [['(a+b+c+d)^{3}<(a+b+c+d)^{2}'], ['a^{3}+b^{3}+c^{3}+d^{3}>(a+b+c+d)^{2}', [0]]];
function heavyPage(conditions) {
  const lines = [...heavyStep];
  for (let i = 0; i < conditions; i++) {
    lines.push([`a<${9 + i}`]);
  }
  return lines;
}
test('all readings of a page share one limit, and without an answer from each there is no mark', () => {
  assert.equal(onPage(heavyPage(0), 1), 'slip');
  assert.equal(onPage(heavyPage(1), 1), 'slip');
  for (const conditions of [8, 40]) {
    const start = Date.now();
    assert.equal(onPage(heavyPage(conditions), 1), 'unsure');
    const time = Date.now() - start;
    // About 0.5 seconds. With 8 conditions it took 2.6 before, and with 40 it took 12.
    assert.ok(time < 1000, `${conditions} conditions: ${time} ms`);
  }
});
test('a page full of answers to other problems does not use up the limit', () => {
  const lines = [['2(x+3)'], ['=2x+3', [0]]];
  for (let i = 0; i < 50; i++) {
    lines.push([`2x=${40 + 2 * i}`]);
    lines.push([`x=${20 + i}`, [lines.length - 1]]);
  }
  assert.equal(onPage(lines, 1), 'slip');
  // The last line on the page still counts. It explains why x=-3 is left out.
  const square = [['x^{2}=9'], ['x=3', [0]]];
  assert.equal(onPage(square, 1), 'slip');
  assert.equal(onPage([...square, ...lines.slice(2), ['x>0']], 1), 'unsure');
});
test('a page asks for one id for each hint, however many readings it has', () => {
  const page = pageOf([['2(x+3)'], ['=2x+3', [0]], ['x<20'], ['x>1']]);
  let calls = 0;
  const newId = () => {
    calls += 1;
    return `mine ${calls}`;
  };
  assert.equal(checkOnPage(page, page.lines[1].id, { newId }).hint.id, 'mine 1');
  assert.equal(calls, 1);
});

// ---- The test sets ----

const steps = (name) => readFileSync(new URL(`../../testsets/steps/${name}.jsonl`, import.meta.url), 'utf8').trim().split('\n').map(JSON.parse);
for (const [name, least] of [['algebra-signs', 0.95], ['algebra-equations', 0.85]]) {
  test(`test set ${name}: no false alarms, and at least ${least * 100}% of slips caught`, () => {
    const alarms = [];
    let [slipCount, caught] = [0, 0];
    for (const { id: record, step, verdict: truth } of steps(name)) {
      const answer = verdict(step).verdict;
      if (truth === 'slip') [slipCount, caught] = [slipCount + 1, caught + (answer === 'slip')];
      else if (answer === 'slip') alarms.push(record);
    }
    assert.deepEqual(alarms, []);
    assert.ok(caught / slipCount >= least, `${caught} of ${slipCount}`);
  });
}
test('test set stay-quiet: no marks on correct work that looks wrong', () => {
  const alarms = steps('stay-quiet').filter((s) => s.step && s.version === 16 && verdict(s.step).verdict === 'slip');
  assert.deepEqual(alarms.map((s) => s.id), []);
});
