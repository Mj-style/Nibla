// Writes down what the math answers in Node, so that the Swift tests can compare.
// Usage: node ios/NiblaMath/Tests/make-answers.mjs
//
// It asks the source files and not the bundles. The answers go to Built/, which isn't in git,
// so they can never be older than the math.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { calculate } from '../../../math/src/calculate.mjs';
import { check, checkLine } from '../../../math/src/checker/check.mjs';

const testsets = new URL('../../../testsets/', import.meta.url);
const output = new URL('./Built/', import.meta.url);

function recordsIn(file) {
  const records = [];
  for (const line of readFileSync(new URL(file, testsets), 'utf8').trim().split('\n')) {
    records.push(JSON.parse(line));
  }
  return records;
}

const options = {
  // The Swift tests give every hint this id too.
  newId: () => 'test-id',
  onError: (error) => {
    throw error;
  },
};

const problems = [];
for (const file of ['arithmetic-and-systems', 'matrices', 'derivatives-and-integrals', 'limits-series-eigen']) {
  for (const { id, latex, ask, topic } of recordsIn(`problems/${file}.jsonl`)) {
    let asked = 'simplify';
    if (ask === 'solve') {
      asked = 'solve';
    } else if (topic === 'inverse' || topic === 'row-reduce') {
      asked = topic;
    }
    const request = { lines: [latex].flat(), asked };
    problems.push({ id, question: JSON.stringify(request), answer: JSON.stringify(calculate(request)) });
  }
}

const steps = [];
for (const file of readdirSync(new URL('steps/', testsets))) {
  for (const [index, { id, step }] of recordsIn(`steps/${file}`).entries()) {
    // Some records are two separate problems and not a step. One step in ten is enough here,
    // because math/test/bundle.test.mjs already compares them all.
    if (!step || index % 10 !== 0) {
      continue;
    }
    steps.push({ id, question: JSON.stringify(step), answer: JSON.stringify(check(step, options)) });
  }
}

// The two steps that may take longest. An iPad runs without the fast compiler, and a step that
// passes the time limit gets no mark, so the Swift tests time these two by themselves.
const slow = [];
for (const { id, step } of recordsIn('steps/algebra-equations.jsonl')) {
  if (id === 'algebra-equations-s259') {
    slow.push({ id, question: JSON.stringify(step), answer: JSON.stringify(check(step, options)) });
  }
}
if (slow.length !== 1) {
  throw new Error('algebra-equations-s259 is gone');
}
// A longer one, from energy with a spring. The spring's term changed sides and kept its sign.
const energy = {
  from: [{ line: 'a', latex: '\\frac{1}{2}mu^{2}+mgh=\\frac{1}{2}mv^{2}+\\frac{1}{2}kx^{2}' }],
  to: { line: 'b', latex: '\\frac{1}{2}mu^{2}+mgh+\\frac{1}{2}kx^{2}=\\frac{1}{2}mv^{2}' },
};
slow.push({ id: 'energy-with-a-spring', question: JSON.stringify(energy), answer: JSON.stringify(check(energy, options)) });

const start = { id: 'a', source: 'typed', follows: [], reading: { latex: '2(x-3)=10' } };
const wrong = { id: 'b', source: 'typed', follows: [{ line: 'a' }], reading: { latex: '2x+6=10' } };
const page = { lines: [start, wrong] };
const lines = [];
for (const { id } of page.lines) {
  lines.push({ id, question: JSON.stringify(page), answer: JSON.stringify(checkLine(page, id, options)) });
}

mkdirSync(output, { recursive: true });
for (const [name, answers] of Object.entries({ problems, steps, lines, slow })) {
  if (answers.length === 0) {
    throw new Error(`there are no ${name}`);
  }
  writeFileSync(new URL(`${name}.json`, output), JSON.stringify(answers));
  console.log(`${answers.length} ${name}`);
}
