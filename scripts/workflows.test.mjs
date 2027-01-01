// A stuck job on GitHub runs for six hours unless it has a limit, so every job needs one.
//
//     node --test scripts/workflows.test.mjs
//
// This reads the workflow files line by line instead of adding a YAML package. It knows only the
// layout these files use (2 spaces for each level), and it complains about any other layout
// rather than passing a job that it could not read.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { test } from 'node:test';

const folder = resolve(import.meta.dirname, '..', '.github', 'workflows');
const leastMinutes = 1;
const mostMinutes = 90;

// The slowest successful runs seen on GitHub, in minutes, rounded up. A limit must be at least
// twice as long, so a slow day does not stop good work.
const slowestMinutes = {
  'core.yml': { test: 24, 'style-and-format': 1 },
  'formats.yml': { test: 1 },
  'math.yml': { test: 5 },
  'testsets.yml': { test: 6 },
};

/** Each job in a workflow, with its own limit. A limit on a step does not count. */
function jobsOf(text) {
  const jobs = {};
  let inJobs = false;
  let job = null;
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === '' || line.trim().startsWith('#')) {
      continue;
    }
    const indent = line.length - line.trimStart().length;
    if (indent === 0) {
      inJobs = /^jobs:\s*(#.*)?$/.test(line);
      job = null;
    } else if (inJobs && indent <= 2) {
      const name = line.match(/^  ([\w-]+):\s*(#.*)?$/);
      if (!name) {
        throw new Error(`Cannot read this as the start of a job: ${line}`);
      }
      job = name[1];
      jobs[job] = null;
    } else if (inJobs && job) {
      const limit = line.match(/^    timeout-minutes:(.*)$/);
      if (limit) {
        jobs[job] = limit[1].replace(/\s#.*$/, '').trim();
      }
    }
  }
  return jobs;
}

/** What is wrong with the limits in one workflow, one sentence for each job. */
function problemsIn(text, slowest = {}) {
  const jobs = Object.entries(jobsOf(text));
  if (jobs.length === 0) {
    return ['No jobs were found.'];
  }
  const problems = [];
  for (const [job, limit] of jobs) {
    if (limit === null) {
      problems.push(`The job ${job} has no timeout-minutes.`);
    } else if (!/^\d+$/.test(limit) || Number(limit) < leastMinutes || Number(limit) > mostMinutes) {
      problems.push(`The job ${job} needs a timeout-minutes from ${leastMinutes} to ${mostMinutes}, not ${limit}.`);
    } else if (Object.hasOwn(slowest, job) && Number(limit) < 2 * slowest[job]) {
      problems.push(`The job ${job} has taken ${slowest[job]} minutes, so ${limit} is too close.`);
    }
  }
  return problems;
}

const files = readdirSync(folder).filter((name) => name.endsWith('.yml') || name.endsWith('.yaml'));

test('there are workflows to check', () => {
  assert.ok(files.length > 0);
});

for (const file of files) {
  test(`every job in ${file} stops by itself`, () => {
    const text = readFileSync(join(folder, file), 'utf8');
    assert.deepEqual(problemsIn(text, slowestMinutes[file]), []);
  });
}

// ---- The reading itself, on small made-up workflows. ----

const start = 'name: Example\non: push\njobs:\n';
const job = (name, ...lines) => [`  ${name}:`, '    runs-on: ubuntu-latest', ...lines, '    steps:', '      - run: echo', ''].join('\n');

test('each of several jobs needs its own limit', () => {
  const text = start + job('one', '    timeout-minutes: 10') + job('two') + job('three', '    timeout-minutes: 90 # the most');
  assert.deepEqual(problemsIn(text), ['The job two has no timeout-minutes.']);
});

test('a limit on a step does not limit the job', () => {
  const text = `${start}  one:\n    runs-on: ubuntu-latest\n    steps:\n      - timeout-minutes: 5\n        run: echo\n      - run: echo\n        timeout-minutes: 5\n`;
  assert.deepEqual(problemsIn(text), ['The job one has no timeout-minutes.']);
});

test('a limit must be a whole number from 1 to 90', () => {
  for (const limit of ['0', '91', '360', '1.5', '${{ matrix.limit }}', '']) {
    assert.equal(problemsIn(start + job('one', `    timeout-minutes: ${limit}`)).length, 1, limit);
  }
  for (const limit of ['1', '90']) {
    assert.deepEqual(problemsIn(start + job('one', `    timeout-minutes: ${limit}`)), [], limit);
  }
});

test('a limit must be well above the slowest normal run', () => {
  const text = start + job('one', '    timeout-minutes: 39');
  assert.equal(problemsIn(text, { one: 20 }).length, 1);
  assert.deepEqual(problemsIn(text, { one: 19 }), []);
});

test('Windows line endings are read too', () => {
  const text = (start + job('one', '    timeout-minutes: 10')).replaceAll('\n', '\r\n');
  assert.deepEqual(problemsIn(text), []);
});

test('a layout that cannot be read fails', () => {
  assert.deepEqual(problemsIn('name: Example\non: push\n'), ['No jobs were found.']);
  assert.throws(() => problemsIn(`${start}  one: { runs-on: ubuntu-latest }\n`));
});
