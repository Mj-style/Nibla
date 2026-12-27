import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { check, checkLine } from '../src/checker/check.mjs';

// The shared format's own checks need `npm ci` in ../formats. Without it, only they are skipped.
const installed = existsSync(new URL('../../formats/node_modules/ajv', import.meta.url));
const { checkProblems, pageProblems } = installed ? await import('../../formats/validate.mjs') : {};
const { proofProblems } = installed ? await import('../../formats/proof.mjs') : {};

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
    ['\\frac{y^{2}}{2}=x+c', 'y^{2}=2x+c'],
    ['x^{2}+2C_{1}x', '=x^{2}+C_{1}x'],
  ],
  'differentials': [['ydy=xdx', 'ydy=dx']],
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
};
for (const [why, steps] of Object.entries(quiet)) {
  for (const [from, to, more] of steps) {
    test(`quiet, ${why}: ${title(from, to)}`, () => assert.notEqual(verdict(stepOf(from, to, more)).verdict, 'slip'));
  }
}

test('an earlier line and a neighbor can be part of the proof', () => {
  const { hint } = verdict(stepOf('x+2=x^{2}', 'x=3', { earlier: ['\\sqrt{x+2}=x'], beside: ['x=-1'] }));
  assert.deepEqual([hint.proof.values, hint.proof.earlier, hint.proof.beside], [{ x: '2' }, [[['2', '2']]], [[['2', '-1']]]]);
});

test('a hint gets the id it is given, for apps without a random id of their own', () => {
  const { hint } = check(stepOf('2x', '=3x'), { newId: () => 'mine' });
  assert.equal(hint.id, 'mine');
});

test('gives up quickly on huge work', () => {
  const start = Date.now();
  assert.equal(verdict(stepOf('(a+b+c+d+g)^{60}', '=(a+b+c+d+g)^{59}')).verdict, 'unsure');
  assert.ok(Date.now() - start < 3000);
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

// ---- The test sets ----

const steps = (name) => readFileSync(new URL(`../../testsets/steps/${name}.jsonl`, import.meta.url), 'utf8').trim().split('\n').map(JSON.parse);
for (const [name, least] of [['algebra-signs', 0.95], ['algebra-equations', 0.6]]) {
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
