import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { staysFast } from './work.mjs';

const ask = (asked, latex) => calculate({ lines: [latex].flat(), asked });
/** Writes a matrix, one string per row: m('1 2', '3 4'). */
const block = (kind) => (...rows) => `\\begin{${kind}}${rows.map((row) => row.split(' ').join('&')).join('\\\\')}\\end{${kind}}`;
const m = block('pmatrix');
const A = m('1 2', '3 4');

const works = [
  ['simplify', `${A}+${A}`, `=${m('2 4', '6 8')}`],
  ['simplify', `2${A}-${A}`, `=${A}`],
  ['simplify', `-\\frac{1}{2}${A}`, `=${m('-\\frac{1}{2} -1', '-\\frac{3}{2} -2')}`],
  ['simplify', `\\frac{${A}}{2}`, `=${m('\\frac{1}{2} 1', '\\frac{3}{2} 2')}`],
  ['simplify', `${A}${m('0 1', '1 0')}`, `=${m('2 1', '4 3')}`],
  ['simplify', `${m('0 1', '1 0')}\\cdot${A}`, `=${m('3 4', '1 2')}`],
  ['simplify', `${A}\\begin{pmatrix}x\\\\y\\end{pmatrix}`, '=\\begin{pmatrix}x+2y\\\\3x+4y\\end{pmatrix}'],
  ['simplify', `${A}^{-1}`, `=${m('-2 1', '\\frac{3}{2} -\\frac{1}{2}')}`],
  ['simplify', `${A}^{2}`, `=${m('7 10', '15 22')}`],
  ['simplify', `${A}^{-2}${A}^{2}`, `=${m('1 0', '0 1')}`],
  ['simplify', `${A}^{0}`, `=${m('1 0', '0 1')}`],
  ['simplify', `${m('1 2 3', '4 5 6')}^{T}`, `=${m('1 4', '2 5', '3 6')}`],
  ['simplify', `${A}^\\top`, `=${m('1 3', '2 4')}`],
  ['simplify', `(${A})^{T}`, `=${m('1 3', '2 4')}`],
  ['simplify', block('vmatrix')('1 2', '3 4'), '=-2'],
  ['simplify', `\\det${A}`, '=-2'],
  ['simplify', '\\begin{pmatrix}1&2\\\\[4pt]3&4\\end{pmatrix}', `=${A}`],
  ['simplify', `\\det\\left(${A}\\right)+1`, '=-1'],
  ['simplify', `|${A}|`, '=-2'],
  ['simplify', block('vmatrix')('a b', 'c d'), '=ad-bc'],
  ['simplify', block('vmatrix')('2-\\lambda 1', '1 2-\\lambda'), '=\\lambda^{2}-4\\lambda+3'],
  ['simplify', `${block('bmatrix')('1 2')}+${block('bmatrix')('1 1')}`, `=${block('bmatrix')('2 3')}`],
  ['determinant', A, '-2'],
  ['determinant', m('0 1', '1 0'), '-1'],
  ['determinant', m('1 2', '2 4'), '0'],
  ['determinant', m('0 2 1', '1 0 0', '0 0 3'), '-6'],
  ['inverse', A, m('-2 1', '\\frac{3}{2} -\\frac{1}{2}')],
  ['inverse', m('0 1', '1 0'), m('0 1', '1 0')],
  ['row-reduce', m('1 2 3', '4 5 6', '7 8 9'), m('1 0 -1', '0 1 2', '0 0 0')],
  ['row-reduce', m('0 0', '0 0'), m('0 0', '0 0')],
  ['row-reduce', m('\\sqrt{2} 2', '1 \\sqrt{2}'), m('1 \\sqrt{2}', '0 0')],
  ['row-reduce', '\\left[\\begin{array}{cc|c}1&1&3\\\\1&-1&1\\end{array}\\right]', '\\left[\\begin{array}{cc|c}1&0&2\\\\0&1&1\\end{array}\\right]'],
];
for (const [asked, latex, answer] of works) {
  test(`${asked} ${latex}`, () => assert.equal(ask(asked, latex).latex, answer));
}

test('gives decimals for every entry', () => {
  assert.equal(ask('inverse', A).decimal, `${m('-2 1', '1.5 -0.5')}`);
  assert.equal(ask('inverse', m('3 0', '0 2')).decimal, `\\approx${m('0.3333333333 0', '0 0.5')}`);
  assert.equal(ask('row-reduce', A).decimal, null);
});

test('says when an answer with letters holds', () => {
  const inverse = ask('inverse', m('a b', 'c d'));
  assert.equal(inverse.latex, m('\\frac{d}{ad-bc} -\\frac{b}{ad-bc}', '-\\frac{c}{ad-bc} \\frac{a}{ad-bc}'));
  assert.deepEqual(inverse.assuming, ['ad-bc\\ne0']);
  assert.deepEqual(ask('determinant', m('a b', 'c d')).assuming, []);
  assert.deepEqual(ask('row-reduce', m('k 1', 'k 1')).assuming, ['k\\ne0']);
  // Nibla would have to pick k=0 or not, and says which it picked.
  assert.equal(ask('row-reduce', m('1 1', '1 k')).assuming[0], 'k-1\\ne0');
});

test('solves a matrix equation', () => {
  assert.equal(ask('solve', '\\begin{aligned}\\begin{pmatrix}3&x\\end{pmatrix}&=\\begin{pmatrix}3&y+1\\end{pmatrix}\\end{aligned}').latex, 'x=y+1');
  // The T is not an unknown.
  assert.equal(ask('solve', '\\begin{pmatrix}a&b\\end{pmatrix}^{T}=\\begin{pmatrix}1\\\\2\\end{pmatrix}').latex, '\\begin{cases}a=1\\\\b=2\\end{cases}');
  const result = ask('solve', `${A}\\begin{pmatrix}x\\\\y\\end{pmatrix}=\\begin{pmatrix}5\\\\6\\end{pmatrix}`);
  assert.equal(result.latex, '\\begin{cases}x=-4\\\\y=\\frac{9}{2}\\end{cases}');
});

const refused = [
  ['no-inverse', 'simplify', `${m('1 2', '2 4')}^{-1}`],
  ['no-inverse', 'inverse', m('1 2', '2 4')],
  ['sizes', 'inverse', m('1 2')],
  ['sizes', 'determinant', m('1 2')],
  ['sizes', 'simplify', `${A}+${m('1 2')}`],
  ['sizes', 'simplify', `${A}+1`],
  ['sizes', 'simplify', `${A}${m('1 2')}`],
  ['sizes', 'simplify', `${m('1 2')}^{2}`],
  ['unsupported', 'simplify', `\\frac{1}{${A}}`],
  ['unsupported', 'simplify', `${A}^{\\frac{1}{2}}`],
  ['unsupported', 'simplify', `${A}!`],
  ['unsupported', 'simplify', `2^{${A}}`],
  ['unreadable', 'simplify', '\\begin{pmatrix}1&2\\\\3\\end{pmatrix}'],
  ['unreadable', 'simplify', '\\begin{pmatrix}1&\\\\3&4\\end{pmatrix}'],
  ['unreadable', 'simplify', '\\begin{pmatrix}1&2'],
  ['unreadable', 'simplify', '\\begin{pmatrix}1&2\\end{bmatrix}'],
  ['not-a-matrix', 'determinant', '3'],
  ['not-a-matrix', 'row-reduce', 'x+1'],
  ['undefined', 'simplify', m('\\frac{1}{0} 2')],
  // AB and BA are different if A and B are matrices, and the page doesn't say.
  ['ambiguous', 'simplify', 'AB-BA'],
  ['ambiguous', 'simplify', '(A+B)^{2}'],
  ['ambiguous', 'simplify', `P^{-1}${A}P`],
  ['ambiguous', 'solve', `A${m('1', '2')}=${m('3', '4')}`],
  ['ambiguous', 'simplify', `\\det${A}${A}`],
];
for (const [problem, asked, latex] of refused) {
  test(`refuses to ${asked} ${latex} as ${problem}`, () => assert.equal(ask(asked, latex).problem, problem));
}
test('still takes capitals from physics', () => {
  assert.equal(ask('simplify', '\\frac{2PV}{2T}').latex, '=\\frac{PV}{T}');
});

test('stays fast on big matrices', () => {
  const letters = [...'abcdkmnpqrstuvwxz'];
  const fourLetters = m(...[0, 1, 2, 3].map((i) => letters.slice(4 * i, 4 * i + 4).join(' ')));
  staysFast(() => ask('determinant', fourLetters), { calls: 34500, steps: 760, seconds: 1 });
  const row = (i, n) => Array.from({ length: n }, (_, j) => ((i * 7 + j * j * 3 + i * j) % 19) - 9).join(' ');
  const tenNumbers = m(...Array.from({ length: 10 }, (_, i) => row(i, 10)));
  staysFast(() => assert.ok(ask('inverse', tenNumbers)), { calls: 207000, steps: 13400, seconds: 1 });
  const sixLetters = m(...Array.from({ length: 6 }, (_, i) => Array.from({ length: 6 }, (_, j) => `x_{${i}${j}}`).join(' ')));
  staysFast(() => ask('inverse', sixLetters), { calls: 14400000, steps: 250000, seconds: 3 });
});

const bank = new URL('../../testsets/problems/matrices.jsonl', import.meta.url);
test('problem bank: matrices', { skip: !existsSync(bank) && 'testsets/ is not merged yet' }, () => {
  const all = readFileSync(bank, 'utf8').trim().split('\n').map((line) => JSON.parse(line));
  assert.ok(all.length >= 100);
  const same = (a, b) => ask('simplify', `(${a})-(${b})`).latex === '=0';
  for (const { id, ask: wanted, latex, answer, matrix } of all) {
    const result = ask(wanted === 'evaluate' ? 'simplify' : wanted, latex);
    if (answer === 'none') assert.equal(result.problem, 'no-inverse', id);
    else if (answer !== undefined) assert.ok(same(result.latex.slice(1), answer), id);
    else {
      const rows = result.latex.match(/\\begin\{pmatrix\}(.*)\\end/)[1].split('\\\\').map((row) => row.split('&'));
      assert.deepEqual(rows.map((row) => row.length), matrix.map((row) => row.length), id);
      rows.forEach((row, i) => row.forEach((entry, j) => assert.ok(same(entry, matrix[i][j]), `${id} at ${i}, ${j}`)));
    }
  }
});
