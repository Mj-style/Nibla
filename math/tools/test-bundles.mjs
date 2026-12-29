// Runs the ordinary tests on the bundles, one file at a time so that the speed tests are fair.
// Usage: npm run test:bundles
//
// Anything written after the command goes to node --test. It finds the test files by itself, so a new one can't be forgotten.
import { readdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const mathFolder = fileURLToPath(new URL('..', import.meta.url));
const files = [];
for (const name of readdirSync(new URL('../test/', import.meta.url))) {
  // bundle.test.mjs compares the bundles with the source files, so it needs both.
  if (name.endsWith('.mjs') && name !== 'bundle.test.mjs') {
    files.push(`test/${name}`);
  }
}
if (files.length === 0) {
  throw new Error('there are no tests to run');
}
console.log(`On the bundles: ${files.join(', ')}`);

const options = ['--import', './tools/use-bundles.mjs', '--test', '--test-concurrency=1', ...process.argv.slice(2)];
const { status } = spawnSync(process.execPath, [...options, ...files], { cwd: mathFolder, stdio: 'inherit' });
// A run that was stopped has no status, and counts as failed.
process.exitCode = status ?? 1;
