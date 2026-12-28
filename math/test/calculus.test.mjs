import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { attempt } from '../src/attempt.mjs';
import { read } from '../src/read.mjs';
import { workOut } from '../src/calculus/numbers.mjs';
import { differentiate } from '../src/calculus/differentiate.mjs';
import { areaUnder } from '../src/calculus/quadrature.mjs';
import { checkArea, checkEqual } from '../src/calculus/check.mjs';

const ask = (latex, asked = 'simplify', variable) => calculate({ lines: [latex], asked, variable });
const tree = (latex) => read(latex, { calculus: true })[0].sides[0];

/** Checks a list of [what is written, answer, what it assumes]. */
function answers(title, cases) {
  for (const [latex, answer, assuming = []] of cases) {
    test(`${title}: ${latex}`, () => {
      const result = ask(latex);
      assert.deepEqual([result.latex ?? result.problem, result.assuming ?? []], [answer, assuming]);
    });
  }
}

answers('derivative', [
  ['\\frac{d}{dx}x^{2}', '=2x'],
  ['\\frac{d}{dx}\\left[x^{5}\\sin(3x)\\right]', '=3x^{5}\\cos(3x)+5x^{4}\\sin(3x)'],
  ['\\frac{d^{2}}{dx^{2}}[x^{3}]', '=6x'],
  ['\\frac{\\mathrm{d}}{\\mathrm{d}t}(t^2)', '=2t'],
  ['\\frac{d}{dx}(x^{2}+5)^{3}', '=6x(x^{2}+5)^{2}'],
  ['\\frac{d}{dx}[x^2]+3', '=2x+3'],
  ['\\frac{d}{dt}(v_0t-\\frac12gt^2)', '=v_{0}-gt'],
  ['\\frac{d}{dx}[5]', '=0'],
  ['\\frac{d}{dx}|x|', '=\\frac{x}{\\left|x\\right|}'],
  ['\\frac{d}{dx}\\int_0^x t^2dt', '=x^{2}'],
]);
answers('integral', [
  ['\\int x\\,dx', '=\\frac{x^{2}}{2}+C'],
  ['\\int x+1 dx', '=\\frac{x^{2}}{2}+x+C'],
  ['\\int\\frac{dx}{x}', '=\\ln\\left|x\\right|+C'],
  ['\\int \\frac{x}{x^2+6}dx', '=\\frac{\\ln(x^{2}+6)}{2}+C'],
  ['\\int e^{2x}\\sin(3x)dx', '=\\frac{2e^{2x}\\sin(3x)}{13}-\\frac{3e^{2x}\\cos(3x)}{13}+C'],
  ['\\int x dx+\\int 2 dx', '=\\frac{x^{2}}{2}+2x+C'],
  ['\\int C x dx', '=\\frac{Cx^{2}}{2}+C_{1}'],
]);
answers('area', [
  ['\\int_0^1 x^{2}dx', '=\\frac{1}{3}'],
  ['\\int_1^0 x^{2}dx', '=-\\frac{1}{3}'],
  ['\\int_0^\\infty e^{-x}dx', '=1'],
  ['\\int_{-\\infty}^{\\infty}e^{-x^2}dx', '=\\sqrt{\\pi}'],
  ['\\int_0^1\\frac{1}{\\sqrt{x}}dx', '=2'],
  ['\\int_{0}^{\\pi} e^{x}\\sin(x)\\,dx', '=\\frac{1}{2}+\\frac{e^{\\pi}}{2}'],
  ['\\int_0^{2\\pi}\\frac{1}{2+\\cos x}dx', '=\\frac{2\\sqrt{3}\\pi}{3}'],
  ['\\int_a^b x^2dx', '=\\frac{b^{3}}{3}-\\frac{a^{3}}{3}'],
  ['\\int_0^1\\sqrt{1+x^3}dx', '\\approx1.111448'],
]);
answers('no end to the area', [
  ['\\int_{-1}^{1}\\frac{1}{x}dx', 'undefined'],
  ['\\int_{-1}^{1}\\frac{1}{x^{2}}dx', 'undefined'],
  ['\\int_0^\\pi\\sec^2(x)dx', 'undefined'],
  ['\\int_1^\\infty\\frac{1}{x}dx', 'undefined'],
]);
answers('says what it takes for granted', [
  ['\\frac{d}{dx}[\\ln x]', '=\\frac{1}{x}', ['x>0']],
  ['\\frac{d}{dx}[\\frac{x^2-1}{x-1}]', '=1', ['x-1\\ne0']],
  ['\\int x^n dx', '=\\frac{x^{n+1}}{n+1}+C', ['n+1\\ne0']],
  ['\\int e^{ax}dx', '=\\frac{e^{ax}}{a}+C', ['a\\ne0']],
  ['\\int\\frac{1}{x^2+a}dx', '=\\frac{\\arctan(\\frac{x}{\\sqrt{a}})}{\\sqrt{a}}+C', ['a>0']],
  ['\\int_0^\\infty e^{-ax}dx', '=\\frac{1}{a}', ['a>0']],
]);
answers('functions', [
  ['\\sin(\\frac{\\pi}{6})+1', '=\\frac{3}{2}'],
  ['\\sin^{2}(x)+\\cos^{2}(x)', '=1'],
  ['\\tan(\\frac{\\pi}{2})', 'undefined'],
  ['\\ln(0)', 'undefined'],
  ['\\ln(-1)', 'not-real'],
]);
answers('refuses', [
  ['\\sin x/2', 'ambiguous'],
  ['\\sin x(x+1)', 'ambiguous'],
  ['\\sin xy', 'ambiguous'],
  ['\\sin(x)^{2}', 'ambiguous'],
  ['\\sin^{-1}(x)', 'ambiguous'],
  ['\\log x', 'ambiguous'],
  ['e^2x', 'ambiguous'],
  ['\\frac{d}{dx}x^2+3x', 'ambiguous'],
  ['\\frac{d}{dx}[x]^2', 'ambiguous'],
  ['\\frac{d}{dx}(xy)', 'ambiguous'],
  ['\\int x dx y', 'ambiguous'],
  ['\\int x', 'unreadable'],
  ['\\int_0 x dx', 'unreadable'],
  ['\\int_0^10 x dx', 'ambiguous'],
  ['\\int_0^x x dx', 'ambiguous'],
  ['\\int\\int x dx dy', 'unsupported'],
  ['x\\int x dx', 'unsupported'],
  ['\\int e^{-x^2}dx', 'unsupported'],
  ['\\int_a^b\\frac{1}{x}dx', 'unsupported'],
  ['\\frac{dy}{dx}', 'unsupported'],
]);

test('differentiates and integrates an expression when asked', () => {
  assert.equal(ask('y=x^{2}+1', 'differentiate').latex, '2x');
  assert.equal(ask('f(x)=x\\sin(x)', 'differentiate').latex, 'x\\cos(x)+\\sin(x)');
  assert.equal(ask('kx^2', 'integrate').latex, '\\frac{kx^{3}}{3}+C');
  assert.equal(ask('x^{2}y', 'integrate', 'y').latex, '\\frac{x^{2}y^{2}}{2}+C');
  assert.equal(ask('ab', 'integrate').problem, 'ambiguous');
  assert.deepEqual(ask('y=2+', 'differentiate').at, [4, 4]);
});

test('gives a decimal only when it is sure of it', () => {
  assert.equal(ask('\\sin(2)').decimal, '\\approx0.9092974268');
  assert.equal(ask('\\int_0^1 x dx').decimal, '=0.5');
  // The two halves cancel almost completely.
  assert.equal(ask('\\sin(10^{15}+\\frac{1}{10^{12}})-\\sin(10^{15})').decimal ?? null, null);
});

test('leaves the new symbols to the calculator', () => {
  // The step checker reads this way, and must stay unsure about them.
  for (const latex of ['\\sin(x)', '\\int x\\,dx', '\\frac{d}{dx}x']) assert.equal(attempt(() => read(latex)).problem, 'unsupported', latex);
});

// ---- The parts that check, each tested on its own ----

test('our own derivative matches the slope between two close points', () => {
  const functions = ['x^{3}\\ln(x)', '\\sin(x)\\tan(x)', '\\sec(x)+\\csc(x)-\\cot(x)', '\\arcsin(\\frac{x}{3})\\arccos(\\frac{x}{3})', '\\arctan(x^{2})', '\\sinh(x)\\cosh(x)+\\tanh(x)', 'x^{x}', '2^{x}', '\\sqrt[3]{x^{2}+1}', '\\frac{e^{2x}}{x^{2}+1}', '|x-2|x', '\\log_{2}(x)', 'x^{\\frac{2}{3}}'];
  for (const latex of functions) {
    const slope = differentiate(tree(latex), 'x');
    for (const x of [0.4, 1.3]) {
      const h = 1e-5;
      const rough = (workOut(tree(latex), { x: x + h }).value - workOut(tree(latex), { x: x - h }).value) / (2 * h);
      assert.ok(Math.abs(rough - workOut(slope, { x }).value) < 1e-7 * (1 + Math.abs(rough)), `${latex} at ${x}`);
    }
  }
});

test('adds up areas, and gives up on those without an end', () => {
  const close = (found, wanted) => assert.ok(found && Math.abs(found.area - wanted) < 1e-9, `${found?.area} is not ${wanted}`);
  close(areaUnder((x) => 1 / Math.sqrt(x), 0, 1), 2);
  close(areaUnder((x) => Math.exp(-x * x), -Infinity, Infinity), Math.sqrt(Math.PI));
  close(areaUnder((x) => Math.sin(50 * x), 0, Math.PI), 0);
  for (const f of [(x) => 1 / x, (x) => 1 / x ** 2, (x) => 1 / (x - 0.3), (x) => Math.tan(3 * x)]) assert.equal(areaUnder(f, -1, 1), null, String(f));
  assert.equal(areaUnder((x) => 1 / x, 1, Infinity), null);
});

test('turns down wrong answers', () => {
  const wrong = [['2x', '2x+\\frac{1}{1000}'], ['\\frac{1}{x}', '\\frac{1}{|x|}'], ['\\cos(x)', '\\cos(-x)+\\frac{x}{10^{6}}']];
  for (const [right, other] of wrong) assert.ok(attempt(() => checkEqual(tree(right), tree(other), 'x')).problem, other);
  const integral = tree('\\int_{0}^{\\pi}\\sin(x)dx');
  assert.equal(attempt(() => checkArea(integral, tree('2'))).problem, undefined);
  for (const other of ['-2', '0', '2+\\frac{1}{10^{6}}']) assert.ok(attempt(() => checkArea(integral, tree(other))).problem, other);
});

// ---- The plan's test for version 12 ----

const bank = readFileSync(new URL('../../testsets/problems/derivatives-and-integrals.jsonl', import.meta.url), 'utf8').trim().split('\n').map((line) => JSON.parse(line));
const asNumber = (text) => text.split('/').map(Number).reduce((a, b) => a / b);
const near = (found, wanted) => Math.abs(found - wanted) <= 1e-9 * Math.max(1, Math.abs(wanted));

test('all 200 problems in the bank match SymPy', () => {
  assert.equal(bank.length, 200);
  const wrong = bank.filter((problem) => {
    const { latex } = ask(problem.latex);
    if (!latex?.startsWith('=')) return true;
    const answer = tree(latex.slice(1).replace(/\+C$/, ''));
    const at = (x) => workOut(answer, { x: asNumber(x) }).value;
    if (problem.samples) return !problem.samples.every((sample) => near(at(sample.at.x), Number(sample.value)));
    if (problem.changes) return !latex.endsWith('+C') || !problem.changes.every(({ from, to, value }) => near(at(to.x) - at(from.x), Number(value)));
    return !near(workOut(answer).value, Number(problem.decimal));
  });
  assert.deepEqual(wrong.map(({ latex }) => latex), []);
});
