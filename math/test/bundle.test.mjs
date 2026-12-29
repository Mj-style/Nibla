// The two files the iPad app loads must give the same answers as the source files.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';
import { check, checkLine } from '../src/checker/check.mjs';
import { calculator, checker, makeBundle } from '../tools/bundle.mjs';
import { bareContext, runIn } from '../tools/bare-context.mjs';

const testsets = new URL('../../testsets/', import.meta.url);

function recordsIn(file) {
  const records = [];
  for (const line of readFileSync(new URL(file, testsets), 'utf8').trim().split('\n')) {
    records.push(JSON.parse(line));
  }
  return records;
}

const checkerBundle = await makeBundle(checker);
const calculatorBundle = await makeBundle(calculator);

/** A bare context with one bundle in it, and a function `ask` that takes and gives text, as the app may do. */
function load(bundle, ask) {
  const context = bareContext();
  runIn(context, bundle.code);
  runIn(context, `let count = 0; const newId = () => 'id-' + (++count); const ask = (text) => { const question = JSON.parse(text); return JSON.stringify(${ask}); };`);
  return runIn(context, 'ask');
}

/** The same kind of ids as in the context, so that hints can be compared too. */
function countingIds() {
  let count = 0;
  return () => {
    count += 1;
    return `id-${count}`;
  };
}

test('the bare context has nothing from Node or a browser', () => {
  const context = bareContext();
  for (const name of ['console', 'crypto', 'require', 'process', 'setTimeout', 'queueMicrotask', 'fetch', 'document', 'window', 'performance', 'structuredClone', 'TextEncoder', 'Intl']) {
    assert.equal(runIn(context, `typeof ${name}`), 'undefined', name);
  }
});

test('each bundle adds one global and nothing else', () => {
  for (const [settings, bundle] of [[checker, checkerBundle], [calculator, calculatorBundle]]) {
    const context = bareContext();
    const before = runIn(context, 'Object.getOwnPropertyNames(globalThis).length');
    runIn(context, bundle.code);
    assert.equal(runIn(context, 'Object.getOwnPropertyNames(globalThis).length'), before + 1);
    assert.equal(runIn(context, `typeof ${settings.globalName}`), 'object');
  }
});

test('the checker bundle gives the same verdicts and hints on every step in testsets/steps', (t) => {
  const ask = load(checkerBundle, 'NiblaChecker.check(question, { newId, onError: (error) => { throw error; } })');
  const newId = countingIds();
  const onError = (error) => {
    throw error;
  };
  let steps = 0;
  let slips = 0;
  for (const file of readdirSync(new URL('steps/', testsets))) {
    for (const { id, step } of recordsIn(`steps/${file}`)) {
      // Some records are two separate problems and not a step.
      if (!step) {
        continue;
      }
      const expected = check(step, { newId, onError });
      assert.equal(ask(JSON.stringify(step)), JSON.stringify(expected), id);
      steps += 1;
      if (expected.verdict === 'slip') {
        slips += 1;
      }
    }
  }
  t.diagnostic(`${steps} steps compared, ${slips} of them slips`);
  assert.ok(steps > 4000);
  assert.ok(slips > 500);
});

test('the checker bundle finds steps on a page', () => {
  const ask = load(checkerBundle, 'NiblaChecker.checkLine(question.page, question.line, { newId })');
  const newId = countingIds();
  const start = { id: 'a', source: 'typed', follows: [], reading: { latex: '2(x-3)=10' } };
  const wrong = { id: 'b', source: 'typed', follows: [{ line: 'a' }], reading: { latex: '2x+6=10' } };
  const page = { lines: [start, wrong] };
  for (const { id } of page.lines) {
    assert.equal(ask(JSON.stringify({ page, line: id })), JSON.stringify(checkLine(page, id, { newId })));
  }
  assert.equal(JSON.parse(ask(JSON.stringify({ page, line: 'b' }))).verdict, 'slip');
});

test('without newId the checker bundle throws a MissingIdError', () => {
  const context = bareContext();
  runIn(context, checkerBundle.code);
  const step = "{ from: [{ line: 'a', latex: '2x' }], to: { line: 'b', latex: '=2x' } }";
  for (const call of [`check(${step})`, `check(${step}, {})`, "checkLine({ lines: [] }, 'a')"]) {
    const thrown = runIn(context, `try { NiblaChecker.${call}; 'nothing'; } catch (error) { error instanceof NiblaChecker.MissingIdError && error.name; }`);
    assert.equal(thrown, 'MissingIdError', call);
  }
});

/** What to ask the calculator: the problem banks, and some lines that it must refuse. */
function requests() {
  const all = [];
  for (const file of ['arithmetic-and-systems', 'matrices', 'derivatives-and-integrals', 'limits-series-eigen']) {
    for (const { latex, ask, topic } of recordsIn(`problems/${file}.jsonl`)) {
      const lines = [latex].flat();
      all.push({ lines, asked: ask === 'solve' ? 'solve' : 'simplify' });
      if (topic === 'inverse' || topic === 'row-reduce') {
        all.push({ lines, asked: topic });
      }
    }
  }
  for (const latex of ['x\\cos(2x)', 'e^{2x}\\sin(3x)', '\\frac{1}{x^{2}+1}', '\\ln(x)', 'f(t)=t^{3}e^{-t}', '\\sqrt{x}', 'x^{x}', '\\tan(x)']) {
    all.push({ lines: [latex], asked: 'differentiate' });
    all.push({ lines: [latex], asked: 'integrate' });
  }
  for (const latex of ['6/2(1+2)', '2+', '\\frac{1}{0}', '9^{9^{9}}', '\\sqrt{-4}', '\\foo', '', '\\int_{-1}^{1}\\frac{1}{x}\\,dx', '\\int e^{\\sqrt{x}}\\,dx']) {
    all.push({ lines: [latex], asked: 'simplify' });
  }
  return all;
}

test('the calculator bundle gives the same answers, with calculus', (t) => {
  const ask = load(calculatorBundle, 'NiblaCalculator.calculate(question)');
  let compared = 0;
  let answered = 0;
  let calculus = 0;
  for (const request of requests()) {
    const text = JSON.stringify(request);
    const expected = calculate(request);
    assert.equal(ask(text), JSON.stringify(expected), text);
    compared += 1;
    if (!expected.problem) {
      answered += 1;
      if (/int|frac\{d|differentiate|integrate/.test(text)) {
        calculus += 1;
      }
    }
  }
  t.diagnostic(`${compared} questions compared, ${answered} with an answer, ${calculus} of those calculus`);
  assert.ok(compared > 400);
  assert.ok(calculus > 200);
});

test('Compute Engine in the checker bundle stops the build', async () => {
  const source = `${checker.source} export { calculate } from './src/calculate.mjs';`;
  await assert.rejects(makeBundle({ ...checker, source }), /compute-engine must not be in nibla-checker/);
  assert.ok(!checkerBundle.code.includes('Compute Engine'));
});

test('a Node module in a bundle stops the build', async () => {
  await assert.rejects(makeBundle({ ...checker, source: "export { readFileSync } from 'node:fs';" }), /node:fs/);
});

test('the license notices are beside the bundles', () => {
  assert.match(calculatorBundle.licenses, /compute-engine 0\.238\.0: MIT[^]*Copyright \(c\) 2019 CortexJS/);
  assert.match(calculatorBundle.licenses, /complex\.js [\d.]+: MIT[^]*Robert Eisele/);
  assert.match(calculatorBundle.licenses, /@arnog\/colors [\d.]+: MIT/);
  assert.match(calculatorBundle.licenses, /esbuild [\d.]+: MIT[^]*Evan Wallace/);
  assert.ok(!checkerBundle.licenses.includes('CortexJS'));
});
