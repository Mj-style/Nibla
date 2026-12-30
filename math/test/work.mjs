// Counts the work some math takes, for the tests that say it stays fast. A clock would also
// count whatever else the computer is doing, so those tests failed on a busy one.
import assert from 'node:assert/strict';
import { Session } from 'node:inspector';
import { attempt } from '../src/attempt.mjs';
import { stepsLeft } from '../src/rational.mjs';

const source = new URL('../src/', import.meta.url).href;
// Far more than any problem may use, so that this limit never stops one.
const plenty = 1e9;
// Room for small changes to the code. Twice the work is still too much.
const room = 1.5;

const session = new Session();
session.connect();

/** Asks Node something. It answers before `post` returns. */
function ask(method, options) {
  let answer;
  session.post(method, options, (error, result) => {
    if (error) {
      throw error;
    }
    answer = result;
  });
  return answer;
}

/**
 * Runs `work` and counts it in two ways. A slow or busy computer changes neither.
 * `calls` is how many times a function in src/ ran.
 * `steps` is what the math spent of its own limit, which also counts how long the numbers are.
 */
export function countWork(work) {
  let steps = 0;
  let finished = false;
  ask('Profiler.enable');
  ask('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
  let files;
  try {
    // An attempt inside another one also spends from the outer one's steps.
    attempt(() => {
      const before = stepsLeft();
      work();
      steps = before - stepsLeft();
      finished = true;
    }, plenty);
    files = ask('Profiler.takePreciseCoverage').result;
  } finally {
    ask('Profiler.stopPreciseCoverage');
    ask('Profiler.disable');
  }
  // `attempt` hides some errors, and work that stopped halfway would look fast.
  assert.ok(finished, 'the work stopped before its end');
  let calls = 0;
  for (const file of files) {
    if (file.url.startsWith(source)) {
      for (const part of file.functions) {
        // Without `detailed` there is one range, the whole function. Counting branches and loops as
        // well would be finer, but Node only counts those in functions it hasn't run before.
        calls += part.ranges[0].count;
      }
    }
  }
  return { calls, steps: Math.round(steps) };
}

/**
 * The seconds a processor spends on `work`, without counting, because that makes it slower.
 * Waiting for a turn on a busy computer isn't included, but it still goes up to about twice as high there.
 */
function processorSeconds(work) {
  const start = process.cpuUsage();
  work();
  const used = process.cpuUsage(start);
  return (used.user + used.system) / 1000000;
}

/**
 * Fails if `work` takes much more than it did when `usual` was written down.
 * If a change is meant to need more work, check that it still feels fast, then write down the new numbers.
 *
 * `usual.seconds` is a limit on processor time, with room for a busy computer. It is for what the
 * counts miss: loops, long numbers and copying inside one function. On the bundles it is the only
 * limit that works, because their code isn't in src/.
 */
export function staysFast(work, usual) {
  let seconds = processorSeconds(work);
  if (seconds > usual.seconds) {
    // Slow by bad luck once is fine. Work that is really too much is slow again.
    seconds = Math.min(seconds, processorSeconds(work));
  }
  assert.ok(seconds <= usual.seconds, `took ${seconds} s of processor time, at most ${usual.seconds}`);
  const { calls, steps } = countWork(work);
  assert.ok(calls <= usual.calls * room, `ran ${calls} functions, usually ${usual.calls}`);
  assert.ok(steps <= usual.steps * room, `spent ${steps} steps, usually ${usual.steps}`);
}
