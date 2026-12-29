// Runs the LaTeX in our examples through the real math engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ComputeEngine } from '@cortex-js/compute-engine';
import { greek } from '../derivative.mjs';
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
  [['(\\sqrt[3]{x})^{3}+1'], '=x+2', { x: '-8' }, [[['-7']]], [['-7', '-6']]],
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

// A d is often only a letter, and a letter that cancels is still there.
const slipsWithD = [
  [['\\frac{d}{4}+3=7'], 'd+3=28', { d: '16' }, [[['7', '7']]], [['19', '28']]],
  [['\\frac{d}{2}+\\frac{d}{8}'], '=\\frac{2d}{10}', { d: '40' }, [[['25']]], [['25', '8']]],
  [['\\frac{d+1}{2}'], '=d+2', { d: '1' }, [[['1']]], [['1', '3']]],
  [['\\frac{d^{2}}{d^{7}}'], '=d^{5}', { d: '2' }, [[['\\frac{1}{32}']]], [['\\frac{1}{32}', '32']]],
  [['\\frac{d}{t}+1'], '=\\frac{d+1}{t}', { d: '2', t: '2' }, [[['2']]], [['2', '\\frac{3}{2}']]],
  [['\\frac{2d}{d(x+1)}'], '=\\frac{2d}{d\\cdot x+1}', { d: '3', x: '1' }, [[['1']]], [['1', '\\frac{3}{2}']]],
  [['d/4+d(x+1)'], '=d/4+d\\cdot x+1', { d: '4', x: '1' }, [[['9']]], [['9', '6']]],
  [['d(b+c)'], '=bd+c', { d: '2', b: '1', c: '1' }, [[['4']]], [['4', '3']]],
  [['\\frac{4-a}{9-a}'], '=\\frac{a-4}{a-4}', { a: '2' }, [[['\\frac{2}{7}']]], [['\\frac{2}{7}', '1']]],
  [['\\frac{4-y}{9-y}'], '=\\frac{y-4}{y-4}', { y: '2' }, [[['\\frac{2}{7}']]], [['\\frac{2}{7}', '1']]],
];
for (const [from, to, ...rest] of slipsWithD) {
  test(`confirms a real slip: ${from.join(' and ')} then ${to}`, () => assert.equal(replay(from, to, ...rest), ''));
}

// Each proof below is wrong in one way.
const badProofs = [
  ['the d has no value', ['\\frac{d}{4}+3=7'], 'd+3=28', {}, [[['7', '7']]], [['19', '28']], /no value for d/],
  ['the d has a value that breaks the old line', ['\\frac{d}{4}+3=7'], 'd+3=28', { d: '4' }, [[['4', '7']]], [['7', '28']], /is false/],
  ['the numbers for the d are made up', ['\\frac{d}{4}+3=7'], 'd+3=28', { d: '16' }, [[['7', '7']]], [['20', '28']], /does not come to/],
  ['the new line with a d is right', ['\\frac{d}{4}+3=7'], 'd+12=28', { d: '16' }, [[['7', '7']]], [['28', '28']], /is true/],
  ['the new line loses the d', ['\\frac{d}{4}+x=7'], 'x=3', { d: '8', x: '5' }, [[['7', '7']]], [['5', '3']], /loses d/],
  ['a letter that cancels has no value', ['\\frac{4-a}{9-a}+b'], '=\\frac{c-4}{c-4}+a+b', { a: '2', b: '1' }, [[['\\frac{9}{7}']]], [['\\frac{9}{7}', '4']], /new variable|no value/],
  ['the letter that cancels is lost', ['\\frac{x}{x}+2'], '=2', { x: '1' }, [[['3']]], [['3', '2']], /loses x/],
  ['the letter that cancels makes a zero below', ['\\frac{4-a}{9-a}'], '=\\frac{a-4}{a-4}', { a: '4' }, [[['0']]], [['0', '1']], /divides by zero/],
  ['a root that cancels has no real value', ['(\\sqrt{x})^{2}+1'], '=x+2', { x: '-1' }, [[['0']]], [['0', '1']], /not a real number/],
  ['a power of a half that cancels has no real value', ['(x^{\\frac{1}{2}})^{2}+1'], '=x+2', { x: '-1' }, [[['0']]], [['0', '1']], /not a real number/],
  ['a d that cancels is zero', ['d+1'], '=\\frac{d}{d}+1', { d: '0' }, [[['1']]], [['1', '2']], /divides by zero/],
];
for (const [what, from, to, values, fromWorked, toWorked, complaint] of badProofs) {
  test(`refuses a proof when ${what}`, () => assert.match(replay(from, to, values, fromWorked, toWorked), complaint));
}

// With every letter a number, these all look false. The numbers given are what the line would come to.
const derivatives = [
  '\\frac{d}{dx}x^{2}', '\\frac{d}{dx}\\left[x^{2}\\right]', '\\dfrac{d}{dx}x^{2}', '\\frac{ d }{ d x }x^{2}', '\\frac d{dx}x^{2}', '\\frac{dy}{dx}', '\\frac{d\\,y}{d\\,x}',
  '\\frac{d^{2}y}{dx^{2}}', '\\frac{d^2}{dx^2}x', '\\frac{\\mathrm{d}}{\\mathrm{d}x}x', '\\frac{\\differentialD y}{\\differentialD x}', '\\frac{d}{d\\theta}x', '\\frac{d}{d\\lambda}x',
  '\\frac{d\\lambda}{d\\mu}', '\\frac{d}{d(x^{2})}x', '\\frac{d\\left(x^{2}\\right)}{d\\left(x\\right)}', 'dy/dx', 'd/d\\lambda', 'd(x^{2}+1)/d\\lambda', 'x(d\\mu/d\\lambda+1)', '\\frac{dy}{y}', 'x\\,dx', 'x d x', '\\frac{1}{\\frac{d}{dx}x}', '\\frac{\\partial y}{\\partial x}',
  // Braces, spaces, fonts, subscripts and other kinds of fraction change nothing.
  '\\frac{d}{d{x}}x^{2}', '\\frac{{d}}{{d}x}x^{2}', '\\frac{d}{{dx}}x', '\\frac{d}{d{}x}x', '\\frac{d{y}}{d{x}}', '\\frac{d}{d~x}x', '\\frac{d}{d\\;x}x', '\\frac{d}{d\\quad x}x',
  '\\frac{d}{d{\\epsilon}}x', '\\frac{d}{d\\,\\nu}x', '\\frac{\\mathrm d}{\\mathrm d x}x', '\\frac{\\mathrm{d}y}{\\mathrm{dx}}', '\\frac{\\text{d}}{\\text{d}\\eta}x',
  '\\frac{d}{dx_{1}}x', '\\frac{d}{d\\epsilon_{1}}x', '\\frac{d}{d{x_{1}}}x', '\\dfrac{d}{d\\eta}x', '\\tfrac{d}{d\\nu}x', '\\cfrac{d}{d{\\nu}}x', '{d\\over d(x)}x',
  '\\frac{d}{d\\sqrt{x}}x', '\\frac{d^{n}}{d\\left(x\\right)^{n}}x', '\\frac{(d)}{d(x)}x', '\\frac{d}{(d(x))}x', '\\frac{d(x)+1}{d(y)}', '\\frac{d}{d\\pi}x', 'd\\div d(x)', 'x\\,d\\Omega', 'x\\,d\\varepsilon',
  '\\partial x', '\\dfrac{\\partial}{\\partial\\epsilon}x', '\\tfrac{\\partial}{\\partial x_{1}}x',
  // A plain d beside a real dx.
  '\\frac{d}{4}\\,dx', 'd+\\frac{dy}{dx}',
  // Without a fraction: spaced out, in braces, or around one term, a power or a root.
  '2x d x', '2x\\,d x', '2x\\, d\\, x', 'x^{2}{d}x', '2x{d}{x}', '2x\\mathrm{d} x', '2x\\,\\text{d} x', 't d t', '2x d(x)', '2x d\\left(x\\right)', '2x{d}(x)', '\\frac{3d}{dx}', '\\frac{2d}{d(x)}x^{2}',
  'd(x^{2})', 'd(x^{2}+1)', 'd(3x)', 'd(-x)', 'd[x^{2}]', 'd(\\sqrt{x}+1)', '(d(x))^{-1}d(x^{2})', '\\int 2x d x', '\\sqrt{x}{d}x', '\\frac{1}{2}{d}x',
];
for (const latex of derivatives) {
  test(`${latex} is a derivative, not a product`, () => {
    const complaint = /unsure for now/;
    assert.match(replay([`x+y+d=${latex}`], 'x+y=d', { x: '1', y: '1', d: '1' }, [[['3', '3']]], [['2', '1']]), complaint);
    assert.match(replay(['x+y=d'], `x+y+d=${latex}`, { x: '1', y: '1', d: '2' }, [[['2', '2']]], [['4', '1']]), complaint);
  });
}

test('a derivative by any letter the math reader knows is refused, so the two lists cannot drift apart', () => {
  const reader = readFileSync(new URL('../../math/src/read.mjs', import.meta.url), 'utf8');
  const [, source] = reader.match(/const greek =\s*\/(.*)\/;/);
  const readerGreek = new RegExp(source);
  const names = [];
  for (const word of source.match(/[a-zA-Z]+/g)) {
    for (const name of [`\\${word}`, `\\var${word}`]) {
      if (readerGreek.test(name)) {
        names.push(name);
      }
    }
  }
  // Fails if the list in the reader is written in a way this test can't take apart.
  assert.ok(names.length >= 30 && names.includes('\\epsilon') && names.includes('\\varepsilon') && names.includes('\\Omega'), names.join(' '));
  for (const name of names) {
    assert.match(name, greek);
    assert.match(replay([`\\frac{d}{d${name}}${name}^{2}`], `=3${name}`, { [name]: '1', d: '1' }, [[['1']]], [['1', '3']]), /unsure for now/, name);
    assert.match(replay([`x\\,d${name}`], '=x', { x: '1', d: '2', [name]: '1' }, [[['2']]], [['2', '1']]), /unsure for now/, name);
  }
});

// Still products: the diameter times pi, and a d with only numbers or a times sign after it.
const plainD = [
  [['d\\pi'], '=2\\pi', { d: '3' }, /loses d/],
  [['\\frac{2}{d}x'], '=2xd', { d: '2', x: '1' }, /^$/, [[['1']]], [['1', '4']]],
  [['\\frac{2}{d}(x)'], '=2xd', { d: '2', x: '1' }, /^$/, [[['1']]], [['1', '4']]],
  [['\\frac2d x'], '=2xd', { d: '2', x: '1' }, /^$/, [[['1']]], [['1', '4']]],
  [['\\sqrt{d}x'], '=2x\\sqrt{d}', { d: '4', x: '1' }, /^$/, [[['2']]], [['2', '4']]],
  [['\\sqrt[3]{d}x'], '=2x\\sqrt[3]{d}', { d: '8', x: '1' }, /^$/, [[['2']]], [['2', '4']]],
  [['2^{d}x'], '=2\\cdot2^{d}\\cdot x', { d: '1', x: '1' }, /^$/, [[['2']]], [['2', '4']]],
  [['v_{d}t+v_{d}t'], '=3v_{d}t', { 'v_{d}': '1', t: '1' }, /^$/, [[['2']]], [['2', '3']]],
  [['d(x+1)'], '=d\\cdot x+1', { d: '3', x: '1' }, /^$/, [[['6']]], [['6', '4']]],
  [['\\frac{x}{d}+\\frac{d}{x}'], '=\\frac{x+d}{d+x}', { d: '2', x: '1' }, /^$/, [[['\\frac{5}{2}']]], [['\\frac{5}{2}', '1']]],
];
for (const [from, to, values, complaint, fromWorked = [[['3\\pi']]], toWorked = [['3\\pi', '2\\pi']]] of plainD) {
  test(`${from[0]} is a product`, () => assert.match(replay(from, to, values, fromWorked, toWorked), complaint));
}
