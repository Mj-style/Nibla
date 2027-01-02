// How the step checker reads conditions that stand elsewhere on a page.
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
  // A case without an answer, beside the plain conditions that an older rule reads.
  ['x\\ge3', '\\left|x-3\\right|=2x', 'x-3=2x'], ['x\\ge0', '\\left|x\\right|=2x+3', 'x=2x+3'], ['3\\le x', 'x<3', '\\left|x-3\\right|=2x', 'x-3=2x'],
  // The new line has no answer at all, so the step leaves them all out.
  ['0<x', 'x\\left|x\\right|=-4', 'x^{2}=-4'],
  // Two ranges, of which one is enough.
  ['x<-2,\\ x>2', '2x^{2}-5x-3=0', 'x=3'], ['-2>x,\\ 2<x', '2x^{2}-5x-3=0', 'x=3'], ['-2>x\\text{ and }x>2', '2x^{2}-5x-3=0', 'x=3'],
  ['-2>x\\quad 2<x', '2x^{2}-5x-3=0', 'x=3'], ['-2>x\\text{ or }2<x', '2x^{2}-5x-3=0', 'x=3'],
  // The older rule takes a plain x for x_1 too.
  ['x>0', 'x_{1}^{2}=4', 'x_{1}=2'],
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

// The value of a, written in other ways than a=5, changes nothing. Main reads only values like a=5.
const otherValues = [
  '5=a', 'b=3,a=5', 'b=3\\text{ and }a=5', '\\begin{cases}a=5\\\\b=3\\end{cases}', 'a=\\pm5', 'a=5\\lor a=3', 'a\\approx5', 'b=3,\\ 0<x,\\ a=5',
  'v=u+at,\\ a=5', '2a=10\\Rightarrow a=5',
];
for (const value of otherValues) {
  test(`${value} on the page hides no slip`, () => {
    for (const [from, to] of [['2(a+3)', '=2a+3'], ['2a=6', 'a=4'], ['3a>6', 'a<2'], ['a^{2}=25', 'a=5']]) {
      assert.equal(beside([value], from, to), 'slip', to);
      assert.equal(onPage([[from], [to, [0]], [value]], 1), 'slip', to);
    }
    // With the 5 put in everywhere, no number proves a slip.
    assert.equal(beside([value], '2a+3', '=13'), 'unsure');
  });
}
test('a value like a=5 counts as before', () => {
  assert.equal(beside(['a=5'], '2(a+3)', '=2a+3'), 'unsure');
  const start = [['20=4a'], ['a=5', [0]], ['a^{2}+2a']];
  assert.equal(onPage([...start, ['=a^{2}+10', [2]]], 3), 'unsure');
  assert.equal(onPage([...start, ['=a^{2}+3a+1', [2]]], 3), 'slip');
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

/** The verdict on the last line of a chain, with other lines on the page. An array among the others is a chain of its own. */
function besideChainsOf(others, chain) {
  const lines = [];
  for (const other of [...others, chain]) {
    for (const [i, latex] of [other].flat().entries()) {
      const follows = [];
      if (i > 0) {
        follows.push(lines.length - 1);
      }
      lines.push([latex, follows]);
    }
  }
  return onPage(lines, lines.length - 1);
}

// A condition that also names a letter the step doesn't use. There is a y for both answers, so it rules out neither.
const withOtherLetter = ['y>2x+1', 'x+y>0', 'x+y<10', '2x+3y<12', 'x^{2}+y^{2}<25', '2x+y\\ne3', 'x+y>1000', '0<y-x', 'xy>0', 'z>y>x', '\\frac{x}{y}>1', 'y>x,\\ z>1000'];
for (const condition of withOtherLetter) {
  test(`${condition} hides no missing answer for x`, () => {
    assert.equal(beside([condition], 'x^{2}=4', 'x=2'), 'slip');
    assert.equal(beside([condition], 'x^{2}-x-6=0', 'x=3'), 'slip');
    assert.equal(beside([condition], '2x+3>7', 'x>5'), 'slip');
  });
}
// Wrong for every number that meets the condition, also where the usual numbers don't meet it.
const besideFarConditions = ['y>5x', 'y>2x+1', 'x+y>500', '0<x<\\frac{1}{100}', '500<x<501', '7000<x', '2<x<\\frac{201}{100}'];
const wrongExpressions = [
  ['2\\sqrt{x}+3\\sqrt{x}', '=6\\sqrt{x}'], ['\\sqrt{9x}', '=9x'], ['\\sqrt{3}(x+2)', '=\\sqrt{3}x+2'], ['\\left|x+3\\right|+2', '=x+6'],
  ['(x-2)^{2}', '=x^{2}-4'], ['(x-2)^{2}+y', '=x^{2}-4+y'], ['y=(x-2)^{2}', '=x^{2}-4'],
];
for (const condition of besideFarConditions) {
  test(`${condition} hides no wrong expression`, () => {
    for (const [from, to] of wrongExpressions) {
      assert.equal(beside([condition], from, to), 'slip', `${from}  |  ${to}`);
    }
  });
}
test('1<x<3 hides no step that is right only for x=2', () => {
  for (const condition of ['1<x<3', '5000<x', '\\text{Let }x>1\\ x<3']) {
    assert.equal(beside([condition], '(x-2)^{2}', '=x^{2}-4'), 'slip', condition);
    assert.equal(beside([condition], '(x-2)^{2}+y', '=x^{2}-4+y'), 'slip', condition);
  }
});
test('a condition that cannot be read excuses only a missing answer', () => {
  for (const condition of ['x\\in A', '\\ln x>0', 'x\\in\\{1,3\\}', '0<x,\\ x\\text{ is an integer}']) {
    assert.equal(beside([condition], '(x-2)^{2}', '=x^{2}-4'), 'slip', condition);
    assert.equal(beside([condition], 'x^{2}=9', 'x=-3\\lor x=4'), 'slip', condition);
    assert.equal(beside([condition], 'x^{2}=9', 'x=3'), 'unsure', condition);
  }
});

// Whole pages of inequality problems. Their lines are conditions too, and trying them all must not use up the limit.
function quadraticProblems(amount) {
  const problems = [];
  for (let n = 1; n <= amount; n += 1) {
    problems.push([`x^{2}-${2 * n + 1}x+${n * (n + 1)}<0`, `(x-${n})(x-${n + 1})<0`, `${n}<x<${n + 1}`]);
  }
  return problems;
}
function linearProblems(amount) {
  const problems = [];
  for (let n = 1; n <= amount; n += 1) {
    problems.push([`${n + 1}x+${n}>${(n + 1) * (n % 5) + n}`, `${n + 1}x>${(n + 1) * (n % 5)}`]);
  }
  return problems;
}
test('a long page of inequality problems hides no wrong inequality', () => {
  for (const others of [quadraticProblems(6), quadraticProblems(20), linearProblems(9), linearProblems(40)]) {
    assert.equal(besideChainsOf(others, ['-2x+1<7', 'x<-3']), 'slip', `${others.length} problems`);
    assert.equal(besideChainsOf(others, ['4x-8<-12', '4x<-20']), 'slip', `${others.length} problems`);
  }
  for (const others of [quadraticProblems(6), linearProblems(9), linearProblems(40)]) {
    assert.equal(besideChainsOf(others, ['2x+6>10', '2x>16']), 'slip', `${others.length} problems`);
  }
});

// An answer worked out in one line belongs to that problem. It isn't given for the whole page.
const answersInOneLine = [
  '2x=6\\Rightarrow x=3', 'x^{2}=4\\Rightarrow x=2', '2x=6\\implies x=3', '2x+1=7\\iff 2x=6\\iff x=3', '2x=6\\Rightarrow 3=x', '2x=6\\therefore x=3', '\\therefore x=3',
  '2x=6\\text{ so }x=3', '2x=6,\\ x=3', '2x=6;x=3', '2x=6\\quad x=3', '2x=6\\ x=3', 'x^{2}=4\\Rightarrow x=2\\lor x=-2', 'x^{2}=4,\\ x=\\pm2', '\\begin{cases}x+y=5\\\\x=3\\end{cases}',
];
for (const answer of answersInOneLine) {
  test(`${answer} does not hide slips elsewhere`, () => {
    assert.equal(beside([answer], '2(x+3)', '=2x+3'), 'slip');
    assert.equal(beside([answer], 'x+7=3', 'x=10'), 'slip');
  });
}
// The middle case of |x-1|+|x+2|=5 has no answer, however its two ends are written. So that step leaves out both.
const middleCase = [
  ['\\text{Case 2: }x\\ge-2\\text{ and }x<1'], ['-2\\le x,\\ x<1'], ['-2\\le x\\land x<1'], ['\\begin{cases}x\\ge-2\\\\x<1\\end{cases}'], ['\\text{Case 2: }\\begin{cases}x\\ge-2\\\\x<1\\end{cases}'],
  ['x\\ge-2', 'x<1'], ['-2\\le x', '1>x'], ['-2\\le x\\ x<1'], ['(x\\ge-2)\\ (x<1)'], ['x+2\\ge0,\\ x-1<0'],
];
for (const others of middleCase) {
  test(`quiet: ${others.join('  |  ')} is the middle case`, () => {
    assert.notEqual(beside(others, '\\left|x-1\\right|+\\left|x+2\\right|=5', '-(x-1)+(x+2)=5'), 'slip');
  });
}

// Two conditions with only a space between them, whatever comes before and however the space is written.
const spaced = [
  '\\text{Let }x>0\\ x<5', 'x\\,>0\\ x<5', '0<x\\ x<5', '0<x~x<5', '0<x\\;x<5', '0<x x<5', '0<x\\,x<5', '\\text{Let }x>0 x<5', '\\text{Let }x>0\\,x<5', '5>x\\ x>0', '5>x\\ -1<x',
  '\\text{Let }0<x\\ \\ x<5', '(x>0)\\ (x<5)', '\\text{Let }x\\ne-1\\ x\\ne6', '\\text{Let }x>0\\ y>1\\ x<5',
];
for (const condition of spaced) {
  test(`quiet: ${condition} are two conditions`, () => {
    assert.notEqual(beside([condition], '(x+1)(x-3)(x-6)=0', 'x=3'), 'slip');
    const withLabel = condition.replace(/(?<!\\[a-z]*)x/g, 'x_{1}');
    assert.notEqual(beside([withLabel], '(x_{1}+1)(x_{1}-3)(x_{1}-6)=0', 'x_{1}=3'), 'slip', withLabel);
  });
}
test('a space inside one condition does not split it', () => {
  // Each of these allows both answers.
  for (const condition of ['-9 < x < 9', '-9<\\,x\\,<9', '9>\\ x', '0<5\\,x+60', 'y<2\\ x']) {
    assert.equal(beside([condition], 'x^{2}=4', 'x=2'), 'slip', condition);
  }
});
test('a comma in a big number is not the end of a condition', () => {
  assert.notEqual(beside(['\\text{Let }x>1,000\\ x<9,000'], '(x-500)(x-2000)(x-9500)=0', 'x=2000'), 'slip');
  assert.equal(beside(['0<x<9,000'], '(x-500)(x-2000)=0', 'x=2000'), 'slip');
  assert.notEqual(beside(['x\\,\\ne1,200'], '(x-1)(x-200)(x-3)=0', 'x=3'), 'slip');
});

test('beside |x|<3, a step that is right only for 2 is still a slip', () => {
  for (const condition of ['\\left|x\\right|<3', '\\left|x-1\\right|<2', '\\left|2x\\right|<5', 'x^{2}+y^{2}<25', '\\sqrt{x^{2}+y^{2}}<5']) {
    assert.equal(beside([condition], '(x-2)^{2}', '=x^{2}-4'), 'slip', condition);
    assert.equal(beside([condition], '(x-2)^{2}+a', '=x^{2}-4+a'), 'slip', condition);
  }
});
test('one number that comes up twice counts once', () => {
  assert.equal(beside(['2\\ne x'], 'x^{2}-4<0', 'x>2'), 'slip');
});
test('a case that is written in pieces', () => {
  const pieces = ['\\text{Case }2:\\ -1<x', '\\text{Case }2:\\ (x\\ge-1)', '\\text{Let }\\begin{cases}x\\ge-1\\\\x<9\\end{cases}', '(x<9)\\;x\\ge-1', '\\therefore x+1>0\\ \\text{and}\\ z>5'];
  for (const condition of pieces) {
    assert.notEqual(beside([condition], '(x+7)(x-3)=0', 'x=3'), 'slip', condition);
  }
});

// What a reviewer found for the rule before this one. Each of these is a slip, whatever the condition says.
const staysSlip = [
  // The step adds an answer.
  ['0<x<1', 'x^{2}-5x+6=0', 'x=\\frac{-5\\pm\\sqrt{25-24}}{2}'], ['2x+6>20', 'x^{2}-5x+6=0', 'x=\\frac{-5\\pm\\sqrt{25-24}}{2}'],
  ['5<x', 'x^{2}-5x+6=0', '(x-2)(x+3)=0'], ['0<x', 'x^{2}=4', 'x=2\\lor x=-3'], ['5<x', 'x^{2}-7x+12=0', 'x=3\\lor x=-4'], ['0<x', 'x^{2}-x-6=0', '(x-3)(x+1)=0'],
  ['8<x', '\\sqrt{x+2}=3', 'x=11'], ['11>x', 'x^{2}-22x+120=0', '(x-10)(x-11)=0'],
  // A label or a task says nothing about x.
  ['\\text{a) }3x<60', 'x^{2}=4', 'x=2'], ['a)\\ 3x<60', 'x^{2}=4', 'x=2'], ['(b)\\ 3x<60', 'x^{2}=4', 'x=2'], ['2.\\ 3x<60', 'x^{2}=4', 'x=2'],
  ['\\text{Solve }3x<60', 'x^{2}=4', 'x=2'], ['\\text{Question 2: }3x<60', 'x^{2}=4', 'x=2'], ['\\text{Graph }3x<60', 'x^{2}=4', 'x=2'], ['\\text{Estimate }3x<60', 'x^{2}=4', 'x=2'],
  // It isn't about equations.
  ['2<x<3', '3x>6', 'x<2'], ['0<x', '(x-2)^{2}', '=x^{2}-4'], ['1<x<3', '(x-2)^{2}', '=x^{2}-4'],
  // The condition joins letters, or is about another one.
  ['z>x^{2}+y^{2}', 'x^{2}=4', 'x=2'], ['y>\\left|x\\right|+\\left|z\\right|', 'x^{2}=4', 'x=2'], ['v_{i}>0', 'v_{f}^{2}=4', 'v_{f}=2'], ['x_{a}>0', 'x_{1}^{2}=4', 'x_{1}=2'],
  ['0<y,\\ n\\text{ is an integer}', 'x^{2}=4', 'x=2'], ['-\\infty<x<\\infty', 'x^{2}=4', 'x=2'], ['x\\in\\{-2,2\\}', 'x^{2}=4', 'x=2'],
  // The condition rules out the answer that was kept too, so the step is wrong whether or not it belongs here.
  ['5<x', 'x^{2}=4', 'x=2'], ['0>x,\\ x\\text{ is an integer}', 'x^{2}=4', 'x=2'],
];
for (const [condition, from, to] of staysSlip) {
  test(`${condition} leaves a slip: ${from}  |  ${to}`, () => {
    assert.equal(beside([condition], from, to), 'slip');
    assert.equal(onPage([[from], [to, [0]], [condition]], 1), 'slip');
  });
}
test('answers of other problems are not conditions', () => {
  for (const other of [['x^{2}-5x+6=0', 'x=2\\lor x=3'], ['x^{2}-5x+6=0', 'x=2,\\ x=3'], ['2x=4', '2=x']]) {
    assert.equal(besideChainsOf([other], ['x^{2}=4', 'x=2']), 'slip', other[1]);
  }
});
test('quiet: a rounded answer, one that earlier lines rule out, and a label before a condition', () => {
  assert.equal(beside(['0<x'], 'x^{2}=2', 'x=1.41'), 'unsure');
  assert.equal(beside(['0<x'], 'x^{4}-5x^{2}+4=0', '(x-1)(x-2)=0'), 'unsure');
  assert.equal(beside(['a)\\ 0<x'], 'x^{2}=4', 'x=2'), 'unsure');
  assert.equal(beside(['(x\\in(0,5])'], 'x^{2}=4', 'x=2'), 'unsure');
  assert.equal(beside(['\\text{positive integer }x<10'], 'x^{2}=4', 'x=2'), 'unsure');
});

// One answer of the new line stands for one answer of the old one. Each page is [condition, old line, lines that
// follow it], and the last of those is the step.
const answersCloseTogether = [
  // An exact answer isn't also another one, rounded.
  ['0<x', '(2x-3)(x-2)(x+1)=0', 'x=2'], ['5>x>1', '(2x-3)(x-2)(x+1)=0', 'x=2'], ['0<x', 'x^{3}-2x^{2}-3x+6=0', 'x=2'],
  ['0<x', 'x^{4}-7x^{2}+12=0', 'x=2'], ['0<x', '(2x-1)(x-1)(x+4)=0', 'x=1'], ['0<x', '(x^{2}-5)(x-2)(x+1)=0', 'x=2'], ['0<x', '(x^{2}-4)(x^{3}-3)=0', 'x=2'],
  // A rounded answer only stands for the closest one, so the other number is new.
  ['0<x', 'x^{2}-x-50=0', 'x=7.59\\lor x=6.59'], ['0<x', 'x^{2}-x-50=0', 'x=6.59\\lor x=7.59'], ['0<x', 'x^{2}-0.5x-12=0', 'x=3.72\\lor x=3.22'],
  ['0<x', 'x^{2}-x-50=0', 'x=7.6\\lor x=8'], ['0<x', 'x^{2}=5', 'x=2.24\\lor x=2.5'],
  // Too far off to be a rounded answer.
  ['0<x', 'x^{2}=2', 'x=1.6'], ['1<x\\ x<6', '(x-2)(x^{2}+x-83)=0', 'x=2\\lor x=9.62'], ['x\\in\\mathbb{N}', '(x-10)(2x-21)(2x+11)=0', 'x=9\\lor x=10'],
  ['x\\in\\mathbb{N}', '(x-18)(2x-37)(2x+1)=0', 'x=18\\lor x=20'],
  // A fraction can be written exactly, so a whole number close to it isn't that answer.
  ['x\\in\\mathbb{N}', '(x+1)(4x-5)(x-21)=0', 'x=21\\lor x=1'],
  // Another line under the same equation gives the close answer already.
  ['0<x', '(x-20)(x+18)=0', 'x=20', 'x=18'], ['x\\in\\mathbb{N}', '(x-20)(x+18)=0', 'x=20', 'x=18'], ['0<x', '(x-20)(x+18)=0', 'x=20', 'x=17'],
  ['0<x', '(x-20)(x+18)=0', 'x=20', 'x=21'], ['0<x', '(x-20)(x+18)=0', 'x=20', 'x=23'], ['0<x', 'x^{2}-x-110=0', 'x=11', 'x=10'],
];
for (const [condition, from, ...under] of answersCloseTogether) {
  test(`one answer is not two: ${condition}  |  ${from}  |  ${under.join('  |  ')}`, () => {
    const above = [[condition], [from]];
    const below = [[from]];
    for (const latex of under) {
      above.push([latex, [1]]);
      below.push([latex, [0]]);
    }
    below.push([condition]);
    assert.equal(onPage(above, above.length - 1), 'slip');
    assert.equal(onPage(below, below.length - 2), 'slip');
  });
}
test('quiet: a close answer that the condition rules out, and answers that are each rounded', () => {
  assert.notEqual(beside(['1.6<x'], '(2x-3)(x-2)(x+1)=0', 'x=2'), 'slip');
  for (const rounded of ['7.59', '7.58', '7.6', '7.5', '8', '\\frac{1+14.2}{2}']) {
    assert.notEqual(beside(['0<x'], 'x^{2}-x-50=0', `x=${rounded}`), 'slip', rounded);
  }
  // 201.414 and 198.586: each number is close enough to be either answer.
  assert.notEqual(beside(['0<x'], '(x+1)(x^{2}-400x+39998)=0', 'x=201.41\\lor x=198.59'), 'slip');
  assert.notEqual(beside(['0<x'], '(x+1)(x^{2}-400x+39998)=0', 'x=198.59\\lor x=201.41'), 'slip');
  assert.notEqual(beside(['0<x'], '(x+1)(3x-5)=0', 'x=1.67'), 'slip');
  assert.notEqual(beside(['0<x'], 'x^{2}=5', 'x=2'), 'slip');
  assert.notEqual(beside(['0<x'], '(x^{2}-3)(x-2)=0', 'x=1.73\\lor x=2'), 'slip');
  assert.notEqual(beside(['0<x'], 'x^{2}=2', 'x=\\sqrt{2}=1.41'), 'slip');
  // The same two answers on two lines.
  assert.notEqual(onPage([['0<x'], ['(x+1)(x^{2}-400x+39998)=0'], ['x=198.59', [1]], ['x=201.41', [1]]], 3), 'slip');
  assert.notEqual(onPage([['0<x'], ['(x^{2}-3)(x-2)=0'], ['x=2', [1]], ['x=1.73', [1]]], 3), 'slip');
});

test('known limit: an old answer that we cannot find, or a condition we cannot read, hides the one left out', () => {
  for (const page of [
    ['0<x', '(x^{2}-4)(x^{3}-x-3)=0', 'x=2'], ['3>x', '\\left|x-3\\right|=3-x', 'x=1'], ['0<x', '\\left|x\\right|=x', 'x=2'], ['\\ln x>0', '(2x-3)(x-2)(x+1)=0', 'x=2'],
  ]) {
    assert.equal(beside([page[0]], page[1], page[2]), 'unsure', page.join('  |  '));
  }
});
test('known false alarm: an exact answer and the same one rounded, side by side under one equation', () => {
  assert.equal(onPage([['0<x'], ['x^{2}=2'], ['x=\\sqrt{2}', [1]], ['x=1.41', [1]]], 3), 'slip');
  assert.notEqual(onPage([['0<x'], ['x^{2}=2'], ['x=\\sqrt{2}', [1]], ['x=1.41', [2]]], 3), 'slip');
});

test('a value with a written space before its sign counts as on main, which reads none there', () => {
  const slips = [
    ['2(a+3)', '=2a+3'], ['2a=6', 'a=4'], ['3a>6', 'a<2'], ['a^{2}=4', 'a=3'], ['a^{2}=4', 'a=2'], ['(a-2)^{2}', '=a^{2}-4'],
  ];
  const right = [['2(a+3)', '=2a+6'], ['\\frac{a}{a-3}=2', 'a=2(a-3)']];
  for (const letter of ['a', 'x']) {
    // The a of \frac stays.
    const rename = (latex) => latex.replace(/(?<![\\a-z])a|a(?![a-z])/g, letter);
    for (const [from, to] of slips) {
      assert.equal(beside([`${letter}\\ =5`], rename(from), rename(to)), 'slip', `${letter}  ${to}`);
    }
    for (const [from, to] of right) {
      assert.equal(beside([`${letter}\\ =5`], rename(from), rename(to)), 'holds', `${letter}  ${to}`);
    }
  }
  assert.equal(beside(['y\\ =2x+1'], 'y=2(x+3)', '=2x+3'), 'slip');
});

const answerSets = [
  'x\\in\\{2,3\\}', 'x\\in\\left\\{2,3\\right\\}', 'x\\in\\{2;3\\}', 'x\\in\\{2\\}\\cup\\{3\\}', 'x\\in\\{\\frac{4}{2},\\sqrt{9}\\}', '\\text{so }x\\in\\{2,3\\}',
];
for (const answers of answerSets) {
  test(`${answers} as the answers of another problem is not a condition`, () => {
    const pages = [
      [['x^{2}-5x+6=0'], [answers, [0]], ['x^{2}=4'], ['x=2', [2]]],
      // Under a line in between, and without a link.
      [['x^{2}-5x+6=0'], ['(x-2)(x-3)=0', [0]], [answers, [1]], ['x^{2}=4'], ['x=2', [3]]],
      [['x^{2}-5x+6=0'], [answers], ['x^{2}=4'], ['x=2', [2]]],
      [[`x^{2}-5x+6=0\\Rightarrow ${answers}`], ['x^{2}=4'], ['x=2', [1]]],
      [[`x^{2}-5x+6=0,\\ ${answers}`], ['x^{2}=4'], ['x=2', [1]]],
    ];
    for (const page of pages) {
      assert.equal(onPage(page, page.length - 1), 'slip', JSON.stringify(page));
    }
    assert.equal(onPage([['x^{2}=4'], ['x=2', [0]], ['x^{2}-5x+6=0'], [answers, [2]]], 1), 'slip');
  });
}
test('wrong answers of another problem, or none, are not a condition either', () => {
  for (const answers of ['x\\in\\{2,4\\}', 'x\\in\\emptyset', 'x\\in\\varnothing', 'x\\in\\{\\}']) {
    assert.equal(besideChainsOf([['x^{2}-5x+6=0', answers]], ['x^{2}=4', 'x=2']), 'slip', answers);
  }
  assert.equal(beside(['\\therefore x\\in\\{2,3\\}'], 'x^{2}=4', 'x=2'), 'slip');
});
test('quiet: a list of the numbers to choose from is a condition', () => {
  for (const list of ['x\\in\\{1,2,3\\}', 'x\\in\\{\\frac{1}{2},2\\}', 'x^{2}=4,\\ x\\in\\{1,2,3\\}']) {
    assert.equal(besideChainsOf([list, ['x^{2}-5x+6=0', 'x=2\\lor x=3']], ['x^{2}=4', 'x=2']), 'unsure', list);
  }
});

// Correct work that still gets a mark, as it did before conditions were read this way. These are known false
// alarms. The one rule in conditions.mjs leaves them out on purpose, and a later change may turn them around.
const knownFalseAlarms = [
  // A case without an answer, where the new line has one that doesn't count.
  ['3\\le x', '\\left|x-3\\right|=2x', 'x-3=2x'], ['\\text{Case 1: }x\\ge3', '\\left|x-3\\right|=2x', 'x-3=2x'], ['0<x', '\\sqrt{x^{2}}=3x+8', 'x=3x+8'],
  ['-1<x', '\\left|x+1\\right|=2x+4', 'x+1=2x+4'],
  // An inequality that was multiplied or divided by something below zero.
  ['3>x', '\\frac{x+1}{x-3}>2', 'x+1<2(x-3)'], ['x-3<0', '\\frac{x+1}{x-3}>2', 'x+1<2(x-3)'], ['(x<3)', '\\frac{x+1}{x-3}>2', 'x+1<2(x-3)'],
  ['x\\in(-\\infty,3)', '\\frac{x+1}{x-3}>2', 'x+1<2(x-3)'], ['\\text{Case 2: }x<3', '\\frac{x+1}{x-3}>2', 'x+1<2(x-3)'], ['0>x', 'x^{2}<3x', 'x>3'],
  // An expression that is right only where the condition holds.
  ['-5>x', '\\sqrt{(x+5)^{2}}', '=-(x+5)'],
  // A condition on x for x_1, and one that needs another letter.
  ['0<x', 'x_{1}^{2}=4', 'x_{1}=2'], ['0<x<y', 'x^{2}=4', 'x=2'], ['y>x,\\ y<0', 'x^{2}=4', 'x=-2'],
  // A value written in another way than a=5, and put in for only one of two letters.
  ['5=a', 'a^{2}+2a', '=a^{2}+10'], ['b=3,\\ a=5', 'a^{2}+2a', '=a^{2}+10'], [['20=4a', '5=a'], 'a^{2}+2a', '=a^{2}+10'],
  // Not every answer of the new line can be found, or the condition has no sign.
  ['0\\ne x', 'x^{6}-x^{2}-x=0', 'x^{5}-x-1=0'], ['x\\text{ is positive}', 'x^{2}=4', 'x=2'],
  // A set without its letter.
  ['\\mathbb{R}\\setminus\\{-2\\}', 'x^{2}=4', 'x=2'],
];
for (const [condition, from, to] of knownFalseAlarms) {
  test(`known false alarm: ${condition}  |  ${from}  |  ${to}`, () => {
    assert.equal(besideChainsOf([condition], [from, to]), 'slip');
  });
}

test('conditions take little time, however long or many they are', () => {
  const pages = [];
  const letters = 'abcdefgh'.split('').map((label) => `x_{${label}}`);
  pages.push([`${letters.join('+')}>0`]);
  const intervals = [];
  const spaced = [];
  const long = [];
  for (let n = 0; n < 400; n += 1) {
    intervals.push(`(${n},${n + 1})`);
    long.push(`-9<${'x\\ '.repeat(150)}x<${n}x`);
    spaced.push('x');
  }
  pages.push([`x\\in${intervals.join('\\cup')}`], [`${spaced.join('\\ ')}>0`], long, quadraticProblems(20));
  for (const others of pages) {
    const start = performance.now();
    besideChainsOf(others, ['x^{2}=4', 'x=2']);
    besideChainsOf(others, ['(x_{1}-2)^{2}+x_{2}+x_{3}+x_{4}+x_{5}+x_{6}+x_{7}+x_{8}', '=x_{1}^{2}-4+x_{2}+x_{3}+x_{4}+x_{5}+x_{6}+x_{7}+x_{8}']);
    // It takes well under a second here. The limit leaves room for a slow computer.
    assert.ok(performance.now() - start < 10000, others[0].slice(0, 30));
  }
});
