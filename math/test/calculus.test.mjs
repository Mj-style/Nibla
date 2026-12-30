import { mock, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { attempt } from '../src/attempt.mjs';
import { read } from '../src/read.mjs';
import { workOut } from '../src/calculus/numbers.mjs';
import { differentiate } from '../src/calculus/differentiate.mjs';
import { areaUnder } from '../src/calculus/quadrature.mjs';
import { checkArea, checkEqual } from '../src/calculus/check.mjs';
import * as clock from '../src/calculus/clock.mjs';
import { write } from '../src/calculus/write.mjs';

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

// ---- Found by reviewers trying to break it ----

answers('a break in the middle of an area', [
  ['\\int_0^{1000}(x^3+\\frac{1}{(x-337)^2})dx', 'undefined'],
  ['\\int_0^1\\frac{1}{1-x}dx', 'undefined'],
  ['\\int_0^{100}\\frac{1}{x-\\pi}dx', 'undefined'],
  ['\\int_0^1x^{-0.99}dx', 'unsupported'],
  ['\\int_0^1\\frac{\\ln(1+x)}{x}dx', '=\\frac{\\pi^{2}}{12}'],
  ['\\int_0^1\\frac{1}{\\sqrt{1-x^2}}dx', '=\\frac{\\pi}{2}'],
  ['\\int_{-1}^{2}\\frac{|x|}{x}dx', '=1'],
]);
answers('letters that decide whether there is an area', [
  ['\\int_3^4\\frac{1}{x-a}dx', 'unsupported'],
  ['\\int_0^1\\frac{1}{4-kx}dx', 'unsupported'],
  ['\\int_0^1 x^n dx', 'unsupported'],
  ['\\int_1^\\infty x^{a-5}dx', 'unsupported'],
  ['\\int_a^b|x|dx', 'unsupported'],
  ['\\int_0^1\\frac{1}{x^2+a^2}dx', '=\\frac{\\arctan(\\frac{1}{\\left|a\\right|})}{\\left|a\\right|}', ['a\\ne0']],
  ['\\int_0^1\\frac{a^2x}{a}dx', '=\\frac{a}{2}', ['a\\ne0']],
  ['\\int_0^L\\sin(\\frac{n\\pi x}{L})dx', '=\\frac{L-L\\cos(\\pi n)}{\\pi n}', ['L\\ne0', 'n\\ne0']],
]);
answers('waves that fade away', [
  ['\\int_0^\\infty e^{-2t}\\sin(3t)dt', '=\\frac{3}{13}'],
  ['\\int_0^\\infty e^{-st}\\sin(3t)dt', '=\\frac{3}{s^{2}+9}', ['s>0']],
  ['\\int_0^\\infty e^{-st}e^{-4t}dt', '=\\frac{1}{s+4}', ['s+4>0']],
  ['\\int_0^\\infty e^{-st}e^{at}dt', '=-\\frac{1}{a-s}', ['s-a>0']],
  ['\\int_{-\\infty}^0 e^{ax}dx', '=\\frac{1}{a}', ['a>0']],
]);
answers('what answers need, said once and simply', [
  ['\\int\\sin(ax)\\cos(bx)dx', '=-\\frac{\\cos(x(a+b))}{2a+2b}-\\frac{\\cos(x(a-b))}{2a-2b}+C', ['a+b\\ne0', 'a-b\\ne0']],
  ['\\int e^{ax}\\sin(bx)dx', '=\\frac{ae^{ax}\\sin(bx)}{a^{2}+b^{2}}-\\frac{be^{ax}\\cos(bx)}{a^{2}+b^{2}}+C', ['a^{2}+b^{2}\\ne0']],
  ['\\int\\frac{dx}{(x-a)(x-b)}', '=\\frac{\\ln\\left|x-a\\right|}{a-b}+\\frac{\\ln\\left|x-b\\right|}{b-a}+C', ['a-b\\ne0']],
  ['\\int\\frac{dx}{\\sqrt{a^2-x^2}}', '=\\arcsin(x\\sqrt{\\frac{1}{a^{2}}})+C', ['a\\ne0']],
  ['\\frac{d}{dx}\\frac{x^2-2500}{x-50}', '=1', ['x-50\\ne0']],
  ['\\frac{d}{dx}\\ln\\sqrt{x}', '=\\frac{1}{2x}', ['x>0']],
  ['\\frac{d^5}{dx^5}\\frac{1}{x^2+1}', '=\\frac{240(-3x^{5}+10x^{3}-3x)}{x^{12}+6x^{10}+15x^{8}+20x^{6}+15x^{4}+6x^{2}+1}'],
]);
answers('something without a value', [
  ['\\frac{d}{dx}[\\frac10]', 'undefined'],
  ['\\frac{d}{dx}[x+\\ln(0)]', 'undefined'],
  ['\\frac{d}{dx}[\\ln(-x^2-1)]', 'unsupported'],
  ['\\int\\ln(-1)dx', 'not-real'],
]);
answers('letters that could change too', [
  ['\\frac{d}{dt}(q)', 'ambiguous'],
  ['\\frac{d}{dt}(\\frac12LI^2)', 'ambiguous'],
  ['\\frac{d}{dt}(v_1t)', 'ambiguous'],
  ['\\int v dt', 'ambiguous'],
  ['\\int P dV', 'ambiguous'],
  ['\\int y dx', 'ambiguous'],
  ['\\int k dx', '=kx+C'],
  ['\\int xy dx', '=\\frac{x^{2}y}{2}+C'],
]);
answers('the constant of integration', [
  ['\\int(C_1x+C)dx', '=\\frac{C_{1}x^{2}}{2}+Cx+C_{2}'],
  ['\\int x dx+C', '=\\frac{x^{2}}{2}+C'],
  ['\\int x dx-\\int x dx', '=C'],
]);
answers('the derivative of an area', [
  ['\\frac{d}{dx}\\int_0^x\\sin(t^2)dt', '=\\sin(x^{2})'],
  ['\\frac{d}{dx}\\int_x^{x^2}t^3dt', '=2x^{7}-x^{3}'],
  ['\\frac{d}{dx}\\int_1^x\\frac1tdt', '=\\frac{1}{x}', ['x>0']],
]);
answers('reads with care', [
  ['\\int x\\,\\mathrm dx', '=\\frac{x^{2}}{2}+C'],
  ['\\int x\\,\\differentialD x', '=\\frac{x^{2}}{2}+C'],
  ['\\int x \\quad dx', '=\\frac{x^{2}}{2}+C'],
  ['\\int 2x dx+3x dx', 'ambiguous'],
  ['\\frac{d}{dx}(x-2)^2+3', 'ambiguous'],
  ['\\frac{d}{dx}x^2\\frac{d}{dx}x', 'ambiguous'],
  ['\\cos\\omega t+\\phi', 'ambiguous'],
  ['e^kt', 'ambiguous'],
  ['x^1/2', 'ambiguous'],
  ['\\ln 2/\\ln 3', '=\\frac{\\ln(2)}{\\ln(3)}'],
  ['\\ln e^x', '=x'],
  ['\\int\\sqrt{x}^3dx', '=\\frac{2x^{\\frac{5}{2}}}{5}+C'],
]);
answers('many derivatives', [
  ['\\frac{d^{10}}{dx^{10}}[e^{x}\\sin(x)]', '=32e^{x}\\cos(x)'],
  ['\\frac{d^{10}}{dx^{10}}x^{10}', '=3628800'],
]);

answers('no false claim that an area has no end', [
  ['\\int_0^1\\frac{\\cos(1/x)}{x}dx', 'unsupported'],
  ['\\int_0^1x^{-0.9999}dx', 'unsupported'],
  ['\\int_{-10^{-9}}^{10^{-9}}\\frac{1}{x^2+10^{-18}}dx', '=500000000\\pi'],
  ['\\int_0^2\\frac{1}{x^2-2x+1}dx', 'undefined'],
  ['\\int_{-1}^1\\frac{1}{x^4+x^2}dx', 'undefined'],
]);
answers("a letter that can't be 0, though the answer doesn't show it", [
  ['\\int_0^1\\frac{a^2x}{(a^2+x^2)^2}dx', '=\\frac{1}{2a^{2}+2}', ['a\\ne0']],
  ['\\int_0^R\\frac{a^2x}{(a^2+x^2)^2}dx', '=\\frac{1}{2}-\\frac{a^{2}}{2(R^{2}+a^{2})}', ['R^{2}+a^{2}\\ne0', 'a\\ne0']],
]);
answers('numbers too close to 0 to tell', [
  ['\\frac{1}{\\cosh^2(20)-\\sinh^2(20)}', 'unsupported'],
  ['\\ln(\\cosh(20)-\\sinh(20))', 'unsupported'],
  ['\\frac{1}{1-\\tanh(20)}', 'unsupported'],
  ['\\sin(\\pi)', '=0'],
  ['\\cos^2(\\frac{\\pi}{2})', '=0'],
  ['\\frac{1}{\\sin(\\pi)}', 'undefined'],
  ['\\log_1(5)', 'undefined'],
]);
answers("nothing taken for granted that isn't needed", [
  ['\\frac{d}{dx}\\int\\frac{1}{x^2-a}dx', '=\\frac{1}{x^{2}-a}'],
  ['\\frac{d}{dx}\\int_0^x a^tdt', '=a^{x}'],
  ['\\int_0^2\\frac{d}{dx}(\\frac{x^2-1}{x-1})dx', '=2'],
  ['\\int_{-1}^2\\frac{d}{dx}(\\ln x)dx', 'unsupported'],
]);
answers('more homework', [
  ['\\int_0^\\infty e^{-st}e^{2t}dt', '=\\frac{1}{s-2}', ['s-2>0']],
  ['\\int_0^\\infty e^{-st}e^{2t}\\cos(3t)dt', '=\\frac{s-2}{s^{2}-4s+13}', ['s-2>0']],
  ['\\int_0^\\infty e^{5t}e^{-3t}dt', 'unsupported'],
  ['\\frac{d}{dt}(A\\cos(\\omega t+\\phi))', '=-A\\omega\\sin(\\omega t+\\phi)'],
  ['\\frac{d}{dt}(Q_0e^{-\\frac{t}{RC}})', '=-\\frac{Q_{0}e^{-\\frac{t}{CR}}}{CR}'],
  ['\\frac{d}{dx}\\int_0^x\\sqrt tdt', '=\\sqrt{x}', ['x>0']],
  ['\\frac{d}{dx}\\int_{x}^{-1}\\frac1tdt', '=-\\frac{1}{x}', ['x<0']],
  ['\\frac{d}{dx}\\int_0^x\\frac1tdt', 'unsupported'],
  ['\\int_0^3\\frac{1}{(x-1)^{2/3}}dx', '=3+3\\sqrt[3]{2}'],
  ['\\int_1^5\\frac{x}{\\sqrt{x-1}}dx', '=\\frac{28}{3}'],
  ['\\int x^{-1/3}dx', '=\\frac{3x^{\\frac{2}{3}}}{2}+C'],
  ['\\int\\frac{x}{\\sqrt{x+1}}dx', '=\\frac{2(x+1)^{\\frac{3}{2}}}{3}-2\\sqrt{x+1}+C'],
  ['k\\int xdx', '=\\frac{kx^{2}}{2}+C'],
  ['\\int\\sin(2x)\\cos(3x)dx', '=\\frac{\\cos(x)}{2}-\\frac{\\cos(5x)}{10}+C'],
]);
answers("conditions that Laplace homework doesn't need", [
  ['\\int_0^\\infty e^{-st}e^{at}\\cos(bt)dt', '=\\frac{s-a}{a^{2}+b^{2}+s^{2}-2as}', ['s-a>0', 'a^{2}-2as+b^{2}+s^{2}\\ne0']],
  ['\\int_0^\\infty e^{-st}e^{2t}\\sin(bt)dt', '=\\frac{b}{b^{2}+s^{2}-4s+4}', ['s-2>0', 'b^{2}+s^{2}-4s+4\\ne0']],
  ['\\int_0^\\infty Ae^{-st}e^{2t}dt', '=\\frac{A}{s-2}', ['s-2>0']],
  ['\\int_0^\\infty e^{-st}(ae^t+b)dt', '=\\frac{a}{s-1}+\\frac{b}{s}', ['s-1>0', 's>0']],
  ['\\int_1^2\\frac{a+1}{(x-1)^{2/3}}dx', '=3a+3'],
]);
answers("an area over a part that doesn't exist", [
  ['\\int_0^{1000}\\frac{d}{dx}(\\sqrt{x-1}^2)dx', 'unsupported'],
  ['\\int_0^{1000}\\frac{d}{dx}(e^{\\ln(x-1)})dx', 'unsupported'],
  ['\\int_0^2\\frac{d}{dx}(x\\sqrt{x-0.004}^2)dx', 'unsupported'],
  ['\\int_1^2\\frac{d}{dx}(\\sqrt{x-1}^2)dx', '=1'],
  ['\\int_0^1\\frac{d}{dx}(x\\ln x)dx', '=0'],
]);
answers('gaps in the limits of an area', [
  ['\\frac{d}{dx}\\int_0^{\\frac{x^2-4}{x-2}}2t\\,dt', '=2x+4', ['x-2\\ne0']],
  ['\\frac{d}{dx}\\int_0^{x^2/x}t\\,dt', '=x', ['x\\ne0']],
  ['\\frac{d}{dx}\\int_0^{\\tan x}\\frac{1}{1+t^2}dt', '=1', ['\\cos(x)\\ne0']],
]);
answers('a constant times something that changes', [
  ['a\\int a\\,da', 'unsupported'],
  ['k\\int k\\,dk', 'unsupported'],
  ['c\\int\\frac1c dc', 'unsupported'],
  ['b(\\int b\\,db+1)', 'unsupported'],
  ['\\frac{d}{da}(a\\int b\\,db)', 'unsupported'],
  ['a\\int x\\,dx', '=\\frac{ax^{2}}{2}+C'],
]);

test('differentiates and integrates an expression when asked', () => {
  assert.equal(ask('y=x^{2}+1', 'differentiate').latex, '2x');
  assert.equal(ask('f(x)=x\\sin(x)', 'differentiate').latex, 'x\\cos(x)+\\sin(x)');
  assert.equal(ask('kx^2', 'integrate').latex, '\\frac{kx^{3}}{3}+C');
  assert.equal(ask('x^{2}y', 'integrate', 'y').latex, '\\frac{x^{2}y^{2}}{2}+C');
  assert.equal(ask('ab', 'integrate').problem, 'ambiguous');
  assert.equal(ask('f(t)=x+t^2', 'differentiate').problem, 'ambiguous');
  assert.equal(ask('x^2dx', 'integrate').latex, '\\frac{x^{3}}{3}+C');
  assert.equal(ask('\\int x dx', 'integrate').latex, '\\frac{x^{2}}{2}+C');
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

// ---- The time limit ----

/** Something written inside itself: 1/(1+1/(1+x)) for \\frac{1}{1+@} two deep, where @ is the inside. */
function nested(outer, depth) {
  let latex = 'x';
  for (let i = 0; i < depth; i++) {
    latex = outer.replaceAll('@', latex);
  }
  return latex;
}
/**
 * Asks, and fails if neither an answer nor a problem comes in time. The limit is 5 seconds, and the rest is
 * room for the last bit of work. It counts processor time, because waiting on a busy computer isn't our work.
 */
function answersInTime(latex, asked) {
  const start = process.cpuUsage();
  const result = ask(latex, asked);
  const used = process.cpuUsage(start);
  const seconds = (used.user + used.system) / 1000000;
  assert.ok(result.latex || result.problem, latex);
  assert.ok(seconds < 6.5, `took ${seconds} s of processor time`);
  return result;
}

/** (x+1)(x+2)(x+3) and so on. */
function manyFactors(count) {
  let latex = '';
  for (let i = 1; i <= count; i++) {
    latex += `(x+${i})`;
  }
  return latex;
}

const fraction = '\\frac{1}{1+@}';
const square = '(@+1)^2';
for (const depth of [10, 30, 50, 200]) {
  test(`stops on time: a derivative nested ${depth} deep`, () => {
    const result = answersInTime(nested(fraction, depth), 'differentiate');
    if (depth === 10) {
      assert.equal(result.latex, '\\frac{1}{3025x^{2}+9790x+7921}');
    }
    if (depth === 200) {
      assert.equal(result.problem, 'too-big');
    }
  });
}
const deep = nested(fraction, 50);
for (const [title, latex, asked] of [
  ['an integral', deep, 'integrate'],
  ['an area', `\\int_0^1${deep}dx`, 'simplify'],
  ['a derivative inside a line', `1+\\frac{d}{dx}${deep}`, 'simplify'],
  ['the limit of an integral', `\\frac{d}{dx}\\int_0^{${deep}}\\cos(t)dt`, 'simplify'],
  ['fractions inside a root', `\\sqrt{${deep}}`, 'differentiate'],
  ['roots', nested('\\sqrt{1+@}', 50), 'differentiate'],
]) {
  test(`stops on time: ${title}, nested 50 deep`, () => {
    answersInTime(latex, asked);
  });
}

test('refuses squares that Compute Engine would work on for too long', () => {
  for (const latex of [nested(square, 6), nested(square, 7), nested(square, 8), `\\frac{x}{${nested(square, 6)}}`, `\\sin(${nested(square, 7)})`, nested('(@+a)^2', 6)]) {
    assert.equal(answersInTime(latex, 'differentiate').problem, 'too-big', latex);
  }
  assert.equal(answersInTime(`\\int_0^1${nested(square, 7)}dx`, 'simplify').problem, 'too-big');
});
test('refuses products of sums however they are written', () => {
  const twoSums = '(@+1)^2(x+2)';
  for (const latex of [nested('(-(@+1))^2', 7), nested('(\\frac{@+1}{2})^2', 7), nested('(2(@+1))^2', 6), nested('((@+1)(@+1))', 7), nested(twoSums, 5), manyFactors(40)]) {
    assert.equal(answersInTime(latex, 'differentiate').problem, 'too-big', latex);
  }
});
test('still answers powers that are not too much', () => {
  assert.ok(ask(manyFactors(10), 'differentiate').latex);
  assert.ok(ask(nested('(@+1)^2(x+2)', 2), 'differentiate').latex);
  assert.match(ask(nested(square, 5), 'differentiate').latex, /^32x\^\{31\}\+992x/);
  assert.equal(ask('(x+1)^{128}', 'differentiate').latex, '128(x+1)^{127}');
  assert.equal(ask(nested('(@)^2', 7), 'differentiate').latex, '128x^{127}');
  // Fractions and cubes aren't multiplied out, and neither is anything outside a derivative.
  assert.ok(ask(nested('\\frac{1}{(@+1)^2}', 7), 'differentiate').latex);
  assert.ok(ask(nested('(@+1)^3', 4), 'differentiate').latex);
  assert.ok(ask(`${nested(square, 7)}+\\sin(x)`).latex);
});

test('writing an answer stops when the time is up', () => {
  const answer = tree(nested(fraction, 5));
  mock.timers.enable({ apis: ['Date'] });
  try {
    clock.start();
    assert.ok(write(answer));
    mock.timers.tick(5001);
    assert.equal(attempt(() => write(answer)).problem, 'too-big');
  } finally {
    mock.timers.reset();
    // The tests below do their own checking, and need time for it.
    clock.start();
  }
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
