// How the step checker reads conditions and values that stand elsewhere on a page.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { checkLine } from '../src/checker/check.mjs';
import { pageProblems } from '../../formats/validate.mjs';
import { proofProblems } from '../../formats/proof.mjs';

const empty = JSON.parse(readFileSync(new URL('../../formats/examples/empty-whiteboard.json', import.meta.url), 'utf8'));
let count = 0;
function id() {
  count += 1;
  return `00000000-0000-4000-8000-${String(count).padStart(12, '0')}`;
}

/** The verdict on one line of a page. Each line is [latex, the places of the lines it follows]. */
function onPage(written, at) {
  const lines = [];
  for (const [i, [latex, follows = []]] of written.entries()) {
    const refs = [];
    for (const n of follows) {
      refs.push({ line: lines[n].id });
    }
    lines.push({ id: id(), source: 'typed', place: { x: 0, y: i * 2000, size: 1800, color: '#1a1a1aff' }, reading: { latex }, follows: refs });
  }
  const items = lines.map((line) => ({ kind: 'line', line: line.id }));
  const page = { ...empty, id: id(), items, lines, hints: [] };
  const answer = checkLine(page, lines[at].id, { newId: id });
  if (answer.hint) {
    page.hints.push(answer.hint);
    assert.deepEqual([pageProblems(page), proofProblems(answer.hint)], [[], []], JSON.stringify(written));
  }
  return answer.verdict;
}

/** The verdict on `to`, which follows `from`, with other lines on the page. */
function beside(others, from, to) {
  const lines = others.map((latex) => [latex]);
  lines.push([from]);
  lines.push([to, [lines.length - 1]]);
  return onPage(lines, lines.length - 1);
}

// Each of these explains why only the positive answer is kept.
const keepsPositive = [
  ['x>0', 'x'], ['\\Delta>0', '\\Delta'], ['\\Omega>0', '\\Omega'], ['x_{1}>0', 'x_{1}'], ['x_{i}>0', 'x_{1}'],
  ['0<x', 'x'], ['0\\le x', 'x'], ['0<x<5', 'x'], ['5>x>0', 'x'], ['x\\,>0', 'x'], ['x\\geqslant0', 'x'], ['x\\gt0', 'x'],
  ['\\text{Let }x>0', 'x'], ['\\text{Case 1: }x>0', 'x'], ['x>0\\text{ m}', 'x'], ['0<x\\text{ m}', 'x'], ['(x>0)', 'x'],
  ['x,y>0', 'x'], ['y,x>0', 'x'], ['y=3,x>0', 'x'], ['0<y\\text{ and }0<x', 'x'], ['\\begin{cases}x>0\\\\y>0\\end{cases}', 'x'],
  ['x+1>0', 'x'], ['0\\ne x+2', 'x'], ['-2\\ne x', 'x'],
  ['x\\in(0,5)', 'x'], ['x\\in\\left[0,\\infty\\right)', 'x'], ['x\\in(0,5)\\cup(7,9)', 'x'], ['x\\in\\mathbb{R}\\setminus\\{-2\\}', 'x'],
  ['x\\notin\\{-2,3\\}', 'x'], ['x\\in\\mathbb{N}', 'x'], ['x\\in\\{2,3\\}', 'x'], ['\\{x\\mid x\\ne-2\\}', 'x'],
];
for (const [condition, letter] of keepsPositive) {
  test(`counts ${condition} on the page for ${letter}`, () => {
    const from = `${letter}^{2}=4`;
    const to = `${letter}=2`;
    assert.equal(beside([], from, to), 'slip');
    assert.equal(beside([condition], from, to), 'unsure');
    assert.equal(onPage([[from], [to, [0]], [condition]], 1), 'unsure');
  });
}

// The letter isn't in the step, or the answer left out is allowed too.
const explainsNothing = [
  ['\\Delta>0', 'x'], ['0<y', 'x'], ['0<y<5', 'x'], ['\\text{Let }y>0', 'x'], ['y,z>0', 'x'], ['0\\ne y', 'x'], ['f(x)>0', 'x'], ['0<f(x)', 'x'],
  ['0<x_{2}', 'x_{1}'], ['0<x_{1}', 'x'], ['0<n', 'x_{n}'],
  ['0\\ne x', 'x'], ['x\\,\\ne0', 'x'], ['-5<x', 'x'], ['-5<x<5', 'x'], ['x\\in[-3,3]', 'x'], ['x\\in\\mathbb{R}', 'x'], ['x\\in\\mathbb{C}', 'x'],
  ['x\\in\\mathbb{Z}', 'x'], ['x\\in\\mathbb{R}\\setminus\\{2\\}', 'x'],
];
for (const [condition, letter] of explainsNothing) {
  test(`${condition} on the page does not hide a missing answer for ${letter}`, () => {
    assert.equal(beside([condition], `${letter}^{2}=4`, `${letter}=2`), 'slip');
  });
}

// Wrong everywhere, so no condition can explain it.
const wrongEverywhere = [['2(x+3)', '=2x+3'], ['x+7=3', 'x=10'], ['2x=6', 'x=4'], ['x^{2}=9', 'x=4'], ['3x-2=10', '3x=8'], ['(x+3)^{2}', '=x^{2}+9+3x']];
const manyForms = [
  '0<x', '0<x<1', '0<x<5', '5>x>0', 'x_{1}>0', 'x\\,>0', '\\text{Let }x>0', '\\left|x\\right|<1', '2x>16', '0\\ne x', '2^{x}>8', '\\ln x>2',
  'x\\in(-\\infty,-2)\\cup(2,\\infty)', 'x\\in\\mathbb{R}\\setminus\\{2\\}', '\\{x\\mid x\\ne2\\}', 'x\\in\\{1,2\\}', 'x\\in\\mathbb{Z}', 'x\\in\\mathbb{Z}^{+}',
  'x\\in\\mathbb{C}', 'x\\in A', 'x\\notin(0,1)', '0\\le x,\\ x\\text{ is an integer}',
];
for (const condition of manyForms) {
  test(`${condition} on the page hides no step that is wrong everywhere`, () => {
    for (const [from, to] of wrongEverywhere) {
      assert.equal(beside([condition], from, to), 'slip', `${from}  |  ${to}`);
    }
  });
}

// Problems on one page that no number fits together, from the reviews of pull request 41.
const contradicting = [
  ['2x>6', 'x>3', '4x<4', 'x<1'], ['x>0', 'x<0'], ['\\text{Case 1: }x>0', '\\text{Case 2: }x<0'], ['x<2', 'x\\ge2'],
  ['\\left|x-4\\right|<1', '3<x<5', '\\left|x+3\\right|<2', '-5<x<-1'], ['x>3', '\\left|x+3\\right|<2'],
  ['\\text{Case 1: }\\left|x\\right|>3', '\\text{Case 2: }\\left|x\\right|<3'], ['2^{x}>8', '2^{x}<4'], ['x+y>5', 'x+y<2'], ['x^{2}>9', 'x^{2}<4'],
  ['\\left|x-2\\right|<5', '-3<x<7', '2x>16', 'x>8'], ['\\sqrt{x}>4', 'x>16', '3x<6', 'x<2'], ['\\frac{1}{x-3}>0', 'x>3', '3x<6', 'x<2'],
  ['\\ln x>2', '3x<6', 'x<2'], ['2^{x}>8', 'x>3', '3x<6', 'x<2'],
];
for (const others of contradicting) {
  test(`${others.join('  |  ')} hide no slip`, () => {
    for (const [from, to] of [['2(x+3)', '=2x+3'], ['5(x-2)', '=5x-2'], ['(x+3)^{2}', '=x^{2}+9'], ['3-(x-4)', '=3-x-4']]) {
      assert.equal(beside(others, from, to), 'slip', `${from}  |  ${to}`);
    }
  });
}

// Correct work, mostly from the same reviews. The last line follows the one before it.
const explained = [
  ['n\\ge0,\\ n\\text{ is an integer}', '2n^{2}-7n+3=0', 'n=3'], ['0\\le n,\\ n\\text{ is an integer}', '2n^{2}-7n+3=0', 'n=3'],
  ['n\\ge0;\\ n\\text{ is an integer}', '2n^{2}-7n+3=0', 'n=3'], ['n\\ge0\\quad n\\text{ is an integer}', '2n^{2}-7n+3=0', 'n=3'],
  ['n>0,\\ \\text{integer}', '2n^{2}-7n+3=0', 'n=3'], ['0<n\\text{ and an integer}', '2n^{2}-7n+3=0', 'n=3'], ['n>0,\\ n\\text{ is even}', 'n^{2}-9n+20=0', 'n=4'],
  ['x>0\\text{ but not }2', 'x^{2}-5x+6=0', 'x=3'], ['0<x\\text{ but not }2', 'x^{2}-5x+6=0', 'x=3'], ['x\\ge0\\text{ except }2', 'x^{2}-5x+6=0', 'x=3'],
  ['x<10,\\ x\\text{ is a length}', '2x^{2}-5x-3=0', 'x=3'], ['x<10\\text{ (length)}', '2x^{2}-5x-3=0', 'x=3'],
  ['x>0', '\\text{Find the larger root.}', 'x^{2}-5x+6=0', 'x=3'], ['n\\in\\mathbb{Z}', '2n^{2}-7n+3=0', 'n=3'],
  // Working in cases, where a case may have no answer.
  ['x\\ge3', '\\left|x-3\\right|=2x', 'x-3=2x'], ['3\\le x', '\\left|x-3\\right|=2x', 'x-3=2x'], ['\\text{Case 1: }x\\ge3', '\\left|x-3\\right|=2x', 'x-3=2x'],
  ['x\\ge0', '\\left|x\\right|=2x+3', 'x=2x+3'], ['0<x', 'x\\left|x\\right|=-4', 'x^{2}=-4'], ['0<x', '\\sqrt{x^{2}}=3x+8', 'x=3x+8'],
  ['3\\le x', 'x<3', '\\left|x-3\\right|=2x', 'x-3=2x'],
  // Two ranges, of which one is enough.
  ['x<-2,\\ x>2', '2x^{2}-5x-3=0', 'x=3'], ['-2>x,\\ 2<x', '2x^{2}-5x-3=0', 'x=3'], ['-2>x\\text{ and }x>2', '2x^{2}-5x-3=0', 'x=3'],
  ['-2>x\\quad 2<x', '2x^{2}-5x-3=0', 'x=3'], ['-2>x\\text{ or }2<x', '2x^{2}-5x-3=0', 'x=3'],
  // A condition on x counts for x_1.
  ['x>0', 'x_{1}^{2}=4', 'x_{1}=2'], ['0<x', 'x_{1}^{2}=4', 'x_{1}=2'], ['0\\le t', 't_1^{2}=4', 't_1=2'],
  // Conditions that some number meets together.
  ['0<x', '5>x', '(x+1)(x-2)(x-6)=0', 'x=2'], ['0<x,\\ 5>x', '(x+1)(x-2)(x-6)=0', 'x=2'], ['x>-2', 'x<2', '\\sqrt{(x^{2}-4)^{2}}', '=4-x^{2}'],
  ['1\\ne x', '3\\ne x', '(x-1)(x+2)(x-3)=0', 'x=-2'], ['x\\,\\ne1,3', '(x-1)(x+2)(x-3)=0', 'x=-2'], ['x\\,\\ne\\pm2', '(x-2)(x+2)(x-3)=0', 'x=3'],
  ['x\\,\\ne2\\text{ or }-2', '(x-2)(x+2)(x-3)=0', 'x=3'],
  // The step is right wherever the condition holds.
  ['4<x<5', '\\left|x-4\\right|+\\left|x-5\\right|', '=1'], ['20<x<30', '\\left|x-20\\right|+\\left|x-30\\right|', '=10'],
  ['0<x', '\\frac{1}{x}>2', '1>2x'], ['0<x', '2x<6', '0<x<3'], ['b<a', '\\sqrt{(a-b)^{2}}', '=a-b'],
];
for (const page of explained) {
  test(`quiet: ${page.join('  |  ')}`, () => {
    assert.notEqual(beside(page.slice(0, -2), page.at(-2), page.at(-1)), 'slip');
  });
}

// Close to the ones above, but the condition doesn't explain the step.
const notExplained = [
  ['0<x', 'x^{2}-5x+6=0', 'x=3'], ['0<x', '5>x', 'x^{2}-5x+6=0', 'x=3'], ['0<x', '9>x', '(x+1)(x-2)(x-6)=0', 'x=2'],
  ['x\\,>0\\lor x<5', '(x+1)(x-2)(x-6)=0', 'x=2'], ['-1\\le x', '\\sqrt{x+1}=4', 'x=14'], ['\\text{Solve for }x', 'x^{2}=4', 'x=2'],
  ['x\\,\\ne\\pm2', '(x-2)(x+2)(x-3)=0', 'x=4'], ['0<x', '4x+8<20', '2x+2<5'], ['0<x<5', 'x+3>5', 'x>8'], ['0<x<1', 'x+3>5', 'x>8'], ['x\\in A', 'x+3>5', 'x>8'],
];
for (const page of notExplained) {
  test(`still a slip: ${page.join('  |  ')}`, () => {
    assert.equal(beside(page.slice(0, -2), page.at(-2), page.at(-1)), 'slip');
  });
}

// The value of a, written in other ways than a=5.
const givesA = [
  '5=a', '2+3=a', 'b=3,a=5', 'a=5,b=3', 'a=5;b=3', 'b=3\\text{ and }a=5', 'b=a=5', '\\begin{cases}a=5\\\\b=3\\end{cases}', '\\begin{cases}b=3\\\\5=a\\end{cases}',
  'a=\\pm2', 'a=2\\lor a=3', 'a=2\\text{ or }a=3', 'a\\approx5', '5\\approx a', 'a=5\\text{ m}', '\\text{Let }b=3,a=5', '(a=5)', 'b=3,\\ 0<x,\\ a=5',
];
for (const value of givesA) {
  test(`is quiet when ${value} is on the page and the step uses a`, () => {
    assert.equal(beside([value], 'a^{2}+2a', '=a^{2}+3a'), 'unsure');
    assert.equal(onPage([['a^{2}+2a'], ['=a^{2}+3a', [0]], [value]], 1), 'unsure');
    assert.equal(beside([value], '2(y+3)', '=2y+3'), 'slip');
  });
}
test('a value worked out elsewhere counts, however it is written', () => {
  for (const value of ['5=a', 'b=3,a=5', 'b=3\\text{ and }5=a', 'a\\approx5']) {
    const start = [['20=4a'], [value, [0]], ['a^{2}+2a']];
    assert.equal(onPage([...start, ['=a^{2}+10', [2]]], 3), 'unsure', value);
    assert.equal(onPage([...start, ['=a^{2}+3a+1', [2]]], 3), 'slip', value);
  }
});
test('an equation to solve gives no value', () => {
  for (const equation of ['x+6=2x', '9=x^{2}', '\\sqrt{x+2}=x', '10=x(x-3)', '\\begin{cases}x+y=5\\\\x-y=1\\end{cases}']) {
    assert.equal(beside([equation], '2(x+3)', '=2x+3'), 'slip', equation);
  }
});

// A chain of = lines beside a condition: the wrong third line is still found.
// A plain x>0 is left out, because it hides these through an older rule in quiet.mjs.
const besideChains = [
  '0<x', '\\left|x\\right|<5', '0<x<9', '2x>6', 'x^{2}>1', '5>x', '\\therefore x>0', '\\text{for }x>0', '\\text{Case 1: }x>0', 'x\\in[0,1]', 'x+y>0',
];
const wrongChains = [
  ['3(x-4)+2', '=3x-12+2', '=3x-14'],
  ['2(x+3)+1', '=2x+6+1', '=2x+8'],
  ['y=3(x-4)+2', '=3x-12+2', '=3x-14'],
];
for (const condition of besideChains) {
  test(`${condition} on the page hides no wrong line in a longer chain`, () => {
    for (const [first, second, third] of wrongChains) {
      assert.equal(onPage([[condition], [first], [second, [1]], [third, [2]]], 3), 'slip', `above: ${third}`);
      assert.equal(onPage([[first], [second, [0]], [third, [1]], [condition]], 2), 'slip', `below: ${third}`);
    }
  });
}

// A condition with something the checker can't work out hides no step that is wrong everywhere.
const hardToRead = [
  '\\ln x>0', '\\cos x>0', '\\sin x>0', '\\left|\\sin x\\right|\\le1', '\\tan x\\ge1', '\\log_{2}x>3', '\\frac{dy}{dx}>0', '-\\infty<x<\\infty',
  'x^{\\circ}<90', '\\sum x>0',
];
for (const condition of hardToRead) {
  test(`${condition} on the page hides no step that is wrong everywhere`, () => {
    for (const [from, to] of [['5x+2=12', '5x=14'], ['2(x+3)', '=2x+3'], ['3(x^{2}-4)', '=3x^{2}-4']]) {
      assert.equal(beside([condition], from, to), 'slip', `${from}  |  ${to}`);
    }
  });
}

// Correct work: each condition rules out another answer, and one of them is not a polynomial.
// The plain one is written both ways round, because x<4 also follows the older rule in page.mjs.
const neededTogether = [
  ['\\left|x-2\\right|>1', 'x<4', '4>x', 'x^{3}-7x^{2}+10x=0', 'x=0'],
  ['\\left|x\\right|>1', 'x>-2', '-2<x', 'x^{3}=9x', 'x=3'],
  ['\\left|x\\right|<4', 'x>3', '3<x', '(2x-7)(x-1)(x-5)=0', 'x=\\frac{7}{2}'],
  ['\\left|x\\right|\\ne2', 'x>1', '1<x', '(x-1)(x-2)(x-5)=0', 'x=5'],
  ['\\sqrt{x}<2', 'x>1', '1<x', '(x-1)(x-3)(x-5)=0', 'x=3'],
  ['2^{x}<4', 'x>0', '0<x', 'x(x-1)(x-5)=0', 'x=1'],
  ['e^{x}>3', 'x<4', '4>x', '(x-1)(x-3)(x-5)=0', 'x=3'],
];
for (const [hard, plain, turned, from, to] of neededTogether) {
  test(`quiet: ${hard} and ${plain} together leave only ${to}`, () => {
    assert.notEqual(beside([hard, plain], from, to), 'slip');
    assert.notEqual(beside([hard, turned], from, to), 'slip');
  });
}

// Two conditions with only a space between them, and a comma in a number.
const besideSpaces = [
  ['x>\\frac{1}{2}\\ x<5', '(x-3)(x-6)=0', 'x=3'],
  ['x>-\\frac{1}{2}\\ x<5', '(x-3)(x-6)=0', 'x=3'],
  ['x\\ne\\frac{1}{2}\\ x\\ne3', '(2x-1)(x-3)(x-4)=0', 'x=4'],
  ['x>1,000\\ x<9000', '(x-2000)(x-9500)=0', 'x=2000'],
  ['1,000<x<5,000', '(x-2000)(x-9500)=0', 'x=2000'],
];
for (const [condition, from, to] of besideSpaces) {
  test(`quiet: ${condition} leaves only ${to}`, () => {
    assert.notEqual(beside([condition], from, to), 'slip');
  });
}
