// How the step checker does on a set of steps, such as testsets/steps/algebra-signs.jsonl.
// Usage: node tools/score-checker.mjs [--list] file.jsonl [more.jsonl]
//
// It leaves out half-written lines and misread symbols, which look exactly like slips. Versions
// 17 and 19 will tell them apart by watching the pen and the reader's doubts.
import { readFileSync } from 'node:fs';
import { check } from '../src/checker/check.mjs';

const files = process.argv.slice(2).filter((arg) => arg !== '--list');
const list = process.argv.includes('--list');
let alarms = 0;
for (const file of files) {
  const records = readFileSync(file, 'utf8').trim().split('\n').map(JSON.parse).filter((record) => record.step && ![17, 19].includes(record.version));
  const count = { false: 0, holds: 0, quiet: 0, caught: 0, missed: 0, reason: 0, fix: 0 };
  const missed = new Map();
  let slowest = 0;
  for (const { id, topic, step, verdict, reason } of records) {
    const start = performance.now();
    const answer = check(step);
    slowest = Math.max(slowest, performance.now() - start);
    const show = `${step.from.map((quote) => quote.latex).join(' ; ')}  ->  ${step.to.latex}`;
    if (verdict !== 'slip') {
      if (answer.verdict === 'slip') console.log(`FALSE ALARM ${id}: ${show}`);
      count[answer.verdict === 'slip' ? 'false' : answer.verdict === 'holds' ? 'holds' : 'quiet'] += 1;
    } else if (answer.verdict === 'slip') {
      count.caught += 1;
      if (answer.hint.fix) count.fix += 1;
      if (answer.hint.reason === reason) count.reason += 1;
      else if (list) console.log(`${id}: said ${answer.hint.reason}, not ${reason}: ${show}`);
    } else {
      count.missed += 1;
      missed.set(topic, [...(missed.get(topic) ?? []), show]);
    }
  }
  alarms += count.false;
  const right = count.false + count.holds + count.quiet;
  const wrong = count.caught + count.missed;
  console.log(`${file}\n  false alarms: ${count.false} of ${right} (${count.holds} proven right, ${count.quiet} unsure)`);
  if (wrong) console.log(`  slips caught: ${count.caught} of ${wrong}, ${count.reason} with the expected reason, ${count.fix} with a corrected line`);
  for (const [topic, shown] of missed) console.log(`  missed ${shown.length} in ${topic}, such as ${shown[0]}`);
  console.log(`  slowest: ${Math.round(slowest)} ms`);
}
process.exitCode = alarms ? 1 : 0;
