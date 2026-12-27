// Answers one JSON request per line, so compare_with_sympy.py can ask thousands at once.
import { readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';

const requests = readFileSync(0, 'utf8').trim().split('\n').map((line) => JSON.parse(line));
/** Whether Nibla reads its own answer back as the same answer. */
function readsBack({ latex }) {
  const plain = latex.replace(/^=/, '');
  return calculate({ lines: [plain], asked: 'simplify' }).latex === `=${plain}`;
}
for (const request of requests) {
  const reply = calculate(request);
  const again = request.asked === 'solve' || !reply.latex || readsBack(reply);
  console.log(JSON.stringify({ ...reply, again }));
}
