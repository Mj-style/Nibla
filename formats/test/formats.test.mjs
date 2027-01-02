import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { checkProblems, decode, pageProblems, rangeProblem } from '../validate.mjs';
import { conditions, definitions, insideRootsAndLogs, lettersUsed, numbersIn, remarks } from '../latex.mjs';

const read = (name) => JSON.parse(readFileSync(new URL(`../examples/${name}.json`, import.meta.url), 'utf8'));
const otherId = '00000000-0000-4000-8000-000000009999';

for (const name of ['empty-whiteboard', 'lined-with-margin', 'typed-slip', 'more-slips', 'handwritten-on-pdf']) {
  test(`${name} is a good page`, () => assert.deepEqual(pageProblems(read(name)), []));
}

// Each case breaks a good page in one way and names the complaint it must cause.
const breaks = [
  ['typed-slip', 'a newer version number', (p) => (p.version = 2), /version/],
  ['typed-slip', 'a slip size nobody knows', (p) => (p.hints[0].size = 'medium'), /size/],
  ['typed-slip', 'a misspelled field', (p) => (p.lines[0].reeding = 1), /additional/],
  ['typed-slip', 'one id used twice', (p) => (p.lines[1].id = p.lines[0].id), /used twice/],
  ['typed-slip', 'text that is not ASCII', (p) => (p.lines[0].reading.latex = 'x≤2'), /pattern/],
  ['typed-slip', 'a typed line with no reading', (p) => delete p.lines[0].reading, /reading/],
  ['typed-slip', 'an answer nobody asked for', (p) => delete p.lines[2].asked, /asked/],
  ['typed-slip', 'conditions on a line that is not an answer', (p) => (p.lines[0].assuming = ['x\\ne1']), /assuming/],
  ['typed-slip', 'an empty list of conditions', (p) => (p.lines[2].assuming = []), /assuming/],
  ...['x-1', 'x\\ne', 'x\\ne1\\lor y', '\\begin{cases}\\end{cases}'].map((condition) => [
    'typed-slip', `${condition} as a condition`, (p) => (p.lines[2].assuming = [condition]), /not a condition/,
  ]),
  ['typed-slip', 'a hint that drops a condition', (p) => {
    p.lines[0] = { ...p.lines[0], source: 'calculated', asked: 'simplify', follows: [{ line: p.lines[3].id }], assuming: ['x\\ne8'] };
  }, /assuming must list/],
  ['typed-slip', 'a line that follows a missing line', (p) => (p.lines[3].follows = [{ line: otherId }]), /not on the page/],
  ['typed-slip', 'lines that follow each other', (p) => (p.lines[0].follows = [{ line: p.lines[1].id }]), /follows itself/],
  ['typed-slip', 'a hint with no proof', (p) => delete p.hints[0].proof, /proof/],
  ['typed-slip', 'a hint about a line that changed', (p) => (p.lines[1].reading.latex = '2x-6=10'), /out of date/],
  ['typed-slip', 'a hint about a step that changed', (p) => (p.lines[1].follows = []), /no longer matches/],
  ['typed-slip', 'a hint part outside its step', (p) => (p.hints[0].parts[0].line = otherId), /outside the step/],
  ['typed-slip', 'a hint part past the end', (p) => (p.hints[0].parts[0].at = [3, 40]), /past the end/],
  ['handwritten-on-pdf', 'a file on an endless page', (p) => (p.size = null), /endless/],
  ['handwritten-on-pdf', 'a margin on a PDF page', (p) => (p.paper.margin = { x: 9000, color: '#e58a8aff' }), /additional/],
  ['lined-with-margin', 'a margin with no color', (p) => delete p.paper.margin.color, /margin.*color/],
  ['lined-with-margin', 'a margin with no position', (p) => delete p.paper.margin.x, /margin.*'x'/],
  ['lined-with-margin', 'a misspelled margin field', (p) => (p.paper.margin.colour = '#e58a8aff'), /margin.*additional/],
  ['lined-with-margin', 'a margin at the very edge', (p) => (p.paper.margin.x = 0), /margin/],
  ['lined-with-margin', 'a margin on the far edge', (p) => (p.paper.margin.x = p.size.width), /margin.*inside/],
  ['lined-with-margin', 'a margin on an endless page', (p) => (p.size = null), /endless.*margin/],
  ['handwritten-on-pdf', 'a page number of 0', (p) => (p.paper.page = 0), /page/],
  ['handwritten-on-pdf', 'channels of different lengths', (p) => p.items[0].points.force.pop(), /different number/],
  ['handwritten-on-pdf', 'time going backwards', (p) => (p.items[0].points.t[2] = -1), /backwards/],
  ['handwritten-on-pdf', 'force above the maximum', (p) => (p.items[0].points.force[1] = 900), /force goes outside/],
  ['handwritten-on-pdf', 'a line using an erased stroke', (p) => p.items.shift(), /not on the page/],
  ['handwritten-on-pdf', 'a stroke in two lines', (p) => p.lines.push({ ...p.lines[0], id: otherId }), /two lines/],
  ['handwritten-on-pdf', 'a symbol outside the LaTeX', (p) => (p.lines[0].reading.symbols[0].at = [3, 4]), /past the end/],
  ['handwritten-on-pdf', 'overlapping symbols', (p) => (p.lines[0].reading.symbols[1].at = [0, 1]), /overlap/],
  ['typed-slip', 'a typed line that is never drawn', (p) => p.items.pop(), /place each/],
  ['typed-slip', 'two hints on one line', (p) => p.hints.push({ ...p.hints[0], id: otherId }), /already has a hint/],
  ['typed-slip', 'a hint naming the wrong page', (p) => (p.hints[0].step.from[0].page = otherId), /no longer matches/],
  ['more-slips', 'a hint that misses another case', (p) => { delete p.hints[0].step.beside; delete p.hints[0].proof.beside; }, /beside/],
  ['typed-slip', 'a hint that ignores an equation further up', (p) => {
    p.lines.push({ ...p.lines[0], id: otherId, reading: { latex: '2x-6=10' } });
    p.items.push({ kind: 'line', line: otherId });
    p.lines[0].follows = [{ line: otherId }];
  }, /earlier must list/],
  ['more-slips', 'a hint that ignores a definition on the page', (p) => {
    p.lines[5].follows.pop();
    p.hints[1].step.from.pop();
    p.hints[1].proof.from.pop();
  }, /defines a/],
];
for (const [name, what, change, complaint] of breaks) {
  test(`catches ${what}`, () => {
    const page = read(name);
    change(page);
    assert.match(pageProblems(page).join('\n'), complaint);
  });
}

// Each case is a definition nobody linked, and a step that uses its letter.
// The step checker uses the same rule, from latex.mjs: the letter counts,
// not the subscript, so y_{1}=5 also matters to a step about y.
const unlinked = [
  ['y_{1}=5', '2y_{1}', '=10=11'],
  ['y_1=5', '2y_1', '=10=11'],
  ['y_{12}=5', '2y_{12}', '=10=11'],
  ['y_{1}=5', '2y', '=10=11'],
  ['\\theta_{1}=5', '2\\theta_{1}', '=10=11'],
  ['f(x)=x', 'f(x)+1', '=x+2'],
  ['f(x)=x', '2f(2)', '=5'],
  ['f(x)=x', "f'(x)", '=2'],
  ["y'=5", '2y', '=10=11'],
  ["f'(x)=x", '2f(2)', '=5'],
  ['x_{n+1}=5', '2x_{n+1}', '=10=11'],
  ['v_{\\max}=5', '2v_{\\max}', '=10=11'],
  ['f(\\theta)=5', '2f(2)', '=10=11'],
  ['f (x)=x', '2f(2)', '=5'],
  ['\\Delta=5', '2\\Delta', '=10=11'],
  ['\\Omega_1=5', '2\\Omega_1', '=10=11'],
  ['\\ell=5', '2\\ell', '=10=11'],
  // These are written low, but they are used, not only labels.
  ['a=5', '\\int_{a}^{9}1dx', '=4=5'],
  ['a=5', '\\log_a(25)', '=2=3'],
  ['n=5', 'x_{n+1}', '=x_{7}'],
  // The n may be a number that says which a this is.
  ['n=3', '2a_{n}', '=10=11'],
  ['n=3', '2a_n', '=10=11'],
  ['k=3', '2a_{nk}', '=10=11'],
  ['n_{1}=3', '2a_{n_{1}}', '=10=11'],
  // Other ways to write a derivative, and functions of more than one letter.
  ['f^{\\prime}(x)=x', '2f(2)', '=5'],
  ['f^\\prime(x)=x', '2f(2)', '=5'],
  ["f^{''}(x)=x", '2f(2)', '=5'],
  ['f^{(3)}(x)=x', '2f(2)', '=5'],
  ['f^{-1}(x)=x', '2f(2)', '=5'],
  ["y_{1}'=5", '2y', '=10=11'],
  ["y'_{1}=5", '2y', '=10=11'],
  ['x^{*}=5', '2x', '=10=11'],
  ['f(x,y)=x+y', '2f(2,3)', '=5'],
  ['f(x_{1},x_{2})=x_{1}', '2f(2,3)', '=5'],
  ['f\\left(x\\right)=x', '2f(2)', '=5'],
  ['f\\,(x)=x', '2f(2)', '=5'],
  ['y(0)=5', '2y', '=10=11'],
  ['f(x+1)=x', '2f(2)', '=5'],
  // Vectors and upright letters.
  ['\\vec{v}=5', '2\\vec{v}', '=10=11'],
  ['\\vec{v}=5', '2v', '=10=11'],
  ['\\vec v=5', '2v', '=10=11'],
  ['\\vec{v}_{1}=5', '2v_{1}', '=10=11'],
  ['\\vec{v_{1}}=5', '2v_{1}', '=10=11'],
  ['\\hat{\\theta}=5', '2\\theta', '=10=11'],
  ['\\mathrm{v}=5', '2\\mathrm{v}', '=10=11'],
  ['\\mathrm{v}=5', '2v', '=10=11'],
  ['v_{\\text{max}}=5', '2v_{\\text{max}}', '=10=11'],
  ['v_\\text{max}=5', '2v', '=10=11'],
  ['v_{\\mathrm{max}}=5', '2v', '=10=11'],
  ['\\hat{\\mathbf{v}}=5', '2v', '=10=11'],
  ['{v}_{1}=5', '2v', '=10=11'],
  ['\\text{Let }a=5', '2a', '=10=11'],
  [' a = 5', '2a', '=10=11'],
  // Turned around, in a list or a system, or with more than one value.
  ...['5=a', 'b=3,a=5', 'a=5;b=3', 'b=a=5', '\\begin{cases}a=5\\\\b=3\\end{cases}', 'a=\\pm2', 'a=2\\lor a=3', 'a\\approx5', 'a:=5', '\\text{Let }b=3,a=5', '(a=5)', 'a=5\\text{ m}'].map(
    (written) => [written, '2a', '=10=11'],
  ),
];
for (const [definition, before, after] of unlinked) {
  test(`catches ${before} when ${definition} is not linked`, () => {
    assert.match(pageProblems(pageWith(definition, before, after)).join('\n'), /defines/);
  });
}

test('a definition of another letter does not matter', () => {
  for (const definition of ['y_{1}=5', 'f(x)=x', "f'(x)=x"]) {
    assert.doesNotMatch(pageProblems(pageWith(definition, '2b', '=10=11')).join('\n'), /defines/);
  }
});

// The same letters, but not the thing that was defined.
const unrelated = [
  ['\\sin(x)=1', '2\\sin(x)'],
  ['\\ln(x)=1', '2\\ln(x)'],
  ['f(x)=x', '2x_f'],
  ['f(x)=x', '2x_{f}'],
  ['f_1=5', '2x\\text{ if }x>0'],
  ['f_1=5', '2x_{\\text{if}}'],
  ['f_1=5', '2\\omega_{f}'],
  ['f_1=5', '2x_\\text{if}'],
  ['f(x)=x', '2x_{if}'],
  ["m'=5", '2v_{max}'],
  // Equations to solve. They don't say what a letter is.
  ['x^{2}=5', '2x'],
  ['2x=5', '2x'],
  ['x(x+1)=6', '2x'],
  ['a(b+c)=6', '2a'],
  ['x<5', '2x'],
  ['5>x', '2x'],
  ['b=3,x<5', '2x'],
  ['x+2=x', '2x'],
  ['P(X=2)=0.3', '2X'],
  ['\\sum_{x=1}^{5}x=b', '2x'],
  ['a=5\\ne6', '2a'],
  ['\\text{a}=5', '2a'],
];
for (const [definition, before] of unrelated) {
  test(`${definition} does not matter to ${before}`, () => {
    assert.doesNotMatch(pageProblems(pageWith(definition, before, '=10=11')).join('\n'), /defines/);
  });
}

test('very long or half-written names are not a problem', () => {
  const many = 20000;
  for (const name of ['\\vec'.repeat(many), '\\vec{'.repeat(many), 'x_{'.repeat(2000), '{'.repeat(many), 'x_', 'x^', 'f(', 'f()', '\\vec', '}', '']) {
    assert.doesNotThrow(() => definitions(`${name}=5`));
    assert.doesNotThrow(() => conditions(`${name}>5`));
    assert.doesNotThrow(() => lettersUsed([name]));
  }
});

test('a long list of names or brackets is quick to read', () => {
  const many = 20000;
  const start = Date.now();
  for (const line of [`${'a,'.repeat(many)}a>0`, `${'a='.repeat(many)}5`, `${'('.repeat(many)}a>0${')'.repeat(many)}`, `a=${'\\pm'.repeat(many)}5`, 'a>0,'.repeat(many)]) {
    definitions(line);
    conditions(line);
  }
  const time = Date.now() - start;
  assert.ok(time < 5000, `${time} ms`);
});
test('a remark in brackets counts', () => {
  assert.deepEqual(conditions('x=2\\ (x>0)').map(({ latex }) => latex), ['x>0']);
  assert.deepEqual(conditions('x=2\\quad\\left(x>0\\right)').map(({ latex }) => latex), ['x>0']);
  assert.deepEqual(definitions('P(X=2)=0.3').map(({ letter }) => letter), []);
});
test('a condition says which letters it is about', () => {
  const about = (latex) => conditions(latex).map(({ letters, latex: plain }) => [letters.map(({ letter }) => letter).join(), plain]);
  assert.deepEqual(about('\\text{Let }x\\,>0'), [['x', 'x\\,>0']]);
  assert.deepEqual(about('0\\leqslant x<5'), [['x', '0\\le x<5']]);
  assert.deepEqual(about('x,y>0'), [['x', 'x>0'], ['y', 'y>0']]);
  assert.deepEqual(about('x<y'), [['x,y', 'x<y']]);
  // Not x: f(x) is positive, not x itself.
  assert.deepEqual(about('f(x)>0'), [['f', 'f(x)>0']]);
  assert.deepEqual(about('a=5'), []);
  assert.deepEqual(about('x\\in\\mathbb{R}'), []);
});

/** The more-slips page, with its a=5 swapped for another definition that its step does not follow. */
function pageWith(definition, before, after) {
  const page = read('more-slips');
  const [step, proof] = [page.hints[1].step, page.hints[1].proof];
  page.lines[3].reading = { latex: definition };
  page.lines[4].reading = { latex: before };
  page.lines[5].reading = { latex: after };
  page.lines[5].follows.pop();
  step.from.pop();
  proof.from.pop();
  step.from[0].latex = before;
  step.to.latex = after;
  return page;
}

test('an answer may carry the conditions it needs', () => {
  const page = read('more-slips');
  const answer = page.lines.find((line) => line.source === 'calculated');
  assert.deepEqual(answer.assuming, ['x-1\\ne0']);
  assert.deepEqual(pageProblems(page), []);
});

test('any plain pattern may have a margin', () => {
  const page = read('lined-with-margin');
  for (const pattern of ['lined', 'grid', 'dotted']) {
    page.paper.pattern = pattern;
    assert.deepEqual(pageProblems(page), []);
  }
  const { kind, color, margin } = page.paper;
  page.paper = { kind, color, margin, pattern: 'blank' };
  assert.deepEqual(pageProblems(page), []);
});

test('a page from a newer app fails only as something new to write', () => {
  // Apps must open this page and save it back unchanged. See the README.
  assert.match(pageProblems(read('from-a-newer-app')).join('\n'), /additional/);
});

test('checking 20,000 strokes stays quick', () => {
  const page = read('handwritten-on-pdf');
  const id = (n) => `00000000-0000-4000-9000-${String(n).padStart(12, '0')}`;
  for (let n = 0; n < 20000; n += 1) page.items.push({ ...page.items[0], id: id(n) });
  const began = performance.now();
  assert.deepEqual(pageProblems(page), []);
  assert.ok(performance.now() - began < 5000);
});

test('a slip needs a hint, and nothing else may carry one', () => {
  const hint = read('typed-slip').hints[0];
  assert.deepEqual(checkProblems({ verdict: 'slip', hint }), []);
  assert.deepEqual(checkProblems({ verdict: 'unsure' }), []);
  assert.notDeepEqual(checkProblems({ verdict: 'slip' }), []);
  assert.notDeepEqual(checkProblems({ verdict: 'holds', hint }), []);
});

test('differences add back up to the real values', () => {
  assert.deepEqual(decode([9000, 210, -10]), [9000, 9210, 9200]);
});

test('a range covers whole commands and closed braces', () => {
  const latex = '\\frac{1}{8}+x';
  assert.equal(rangeProblem([0, 11], latex), null);
  assert.equal(rangeProblem([6, 7], latex), null);
  assert.match(rangeProblem([2, 11], latex), /in half/);
  assert.match(rangeProblem([5, 7], latex), /open/);
  assert.match(rangeProblem([0, 15], '\\begin{pmatrix}1\\end{pmatrix}'), /open/);
});

test('remarks says what the words in a line are about', () => {
  const about = (latex) => {
    const { words, letters, hasNoLetter } = remarks(latex);
    return [words, [...letters].join(), hasNoLetter];
  };
  assert.deepEqual(about('t\\text{ is positive}'), ['ispositive', 't', false]);
  assert.deepEqual(about('\\text{length}>0'), ['length', '', true]);
  assert.deepEqual(about('x=-2\\text{ m}'), ['m', '', false]);
  assert.deepEqual(about('x=-2'), ['', '', false]);
  // These only begin like is or in.
  assert.deepEqual(about('x\\text{-intercepts}'), ['-intercepts', '', false]);
  assert.deepEqual(about('x\\text{ increases}'), ['increases', '', false]);
});

test('numbersIn reads a list, a point or a set, and nothing else', () => {
  assert.deepEqual(numbersIn('-1'), ['-1']);
  assert.deepEqual(numbersIn('\\left(-1,3\\right)'), ['-1', '3']);
  assert.deepEqual(numbersIn('\\left\\{2,\\frac{1}{2}\\right\\}'), ['2', '\\frac{1}{2}']);
  for (const latex of ['x=1', '1+2', '(x,3)', '']) {
    assert.deepEqual(numbersIn(latex), [], latex);
  }
});

test('insideRootsAndLogs finds what may not be negative', () => {
  assert.deepEqual(insideRootsAndLogs('y=\\sqrt{t}+\\ln\\left(x-1\\right)'), ['t', 'x-1']);
  assert.deepEqual(insideRootsAndLogs('y=\\sqrt[3]{t}'), []);
  assert.deepEqual(insideRootsAndLogs('y=\\sqrt{'), []);
});

test('conditions gives every number that is ruled out', () => {
  const about = (latex) => conditions(latex).map(({ latex: plain, isChoice }) => [plain.replace(/[ +]/g, ''), isChoice]);
  for (const latex of ['x\\ne2,-2', 'x\\ne\\pm2', 'x\\ne2\\text{ or }-2', 'x\\ne2\\lor x\\ne-2']) {
    assert.deepEqual(about(latex), [['x\\ne2', false], ['x\\ne-2', false]], latex);
  }
  assert.deepEqual(about('x>2\\lor x<-2'), [['x>2', true], ['x<-2', true]]);
});

test('conditions reads a set as the numbers in it', () => {
  const about = (latex) => conditions(latex).map(({ latex: plain, isKind }) => [plain.replace(/ /g, ''), isKind]);
  assert.deepEqual(about('x\\in(0,5]'), [['0<x\\le5', false]]);
  assert.deepEqual(about('x\\in\\left[0,\\infty\\right)'), [['0\\lex', false]]);
  assert.deepEqual(about('x\\in(-\\infty,2)'), [['x<2', false]]);
  assert.deepEqual(about('x\\in(-\\infty,\\infty)'), []);
  assert.deepEqual(about('x\\notin\\{1,2\\}'), [['x\\ne1', false], ['x\\ne2', false]]);
  assert.deepEqual(about('n\\in\\mathbb{Z}'), [['n\\in\\mathbb{Z}', true]]);
  // This is more than a kind of number, and nothing here can read it.
  assert.deepEqual(about('x\\in\\mathbb{Z}^{+}'), [['x\\in\\mathbb{Z}^{+}', false]]);
  assert.deepEqual(about('x\\in(0,1)\\cup(2,3)'), [['x\\in(0,1)\\cup(2,3)', false]]);
});

test('conditions keeps a number whole, and two conditions apart', () => {
  const about = (latex) => conditions(latex).map(({ latex: plain }) => plain);
  assert.deepEqual(about('x>1,000'), ['x>1000']);
  assert.deepEqual(about('x>2,5'), ['x>2.5']);
  assert.deepEqual(about('x>0,5<y'), ['x>0', '5<y']);
  assert.deepEqual(about('x>0,y>5'), ['x>0', 'y>5']);
  assert.deepEqual(about('x\\ne2,300'), ['x\\ne2', 'x\\ne300']);
  assert.deepEqual(about('x>0\\ y>0'), ['x>0', 'y>0']);
  // Here the 2 belongs to the x.
  assert.equal(about('0<2\\ x<5').length, 1);
});

test('a line of roots that never close is quick to read', () => {
  const start = performance.now();
  assert.deepEqual(insideRootsAndLogs('\\sqrt{'.repeat(20000)), []);
  remarks('\\text{'.repeat(20000));
  conditions('\\text{'.repeat(20000));
  conditions('x\\ne('.repeat(20000));
  assert.ok(performance.now() - start < 1000);
});
