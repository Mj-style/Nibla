// A second opinion on the algebra steps, from a different math engine.
// Usage: node tools/check-proofs.mjs   (run `npm ci` in ../formats first)
//
// It runs every proof through formats/proof.mjs, which works in Compute Engine instead
// of SymPy. Proofs of real slips must pass. The "tempting" proofs in stay-quiet must
// be turned down, because that work is correct.
import { readFileSync } from 'node:fs';
import { proofProblems } from '../../formats/proof.mjs';

const read = (name) => readFileSync(new URL(`../steps/${name}.jsonl`, import.meta.url), 'utf8').trim().split('\n').map(JSON.parse);
// Compute Engine reads 4x-[5x-1] as a list, not a bracket. The math team has to handle that,
// but here we only want its arithmetic.
const round = ({ latex, ...quote }) => ({ ...quote, latex: latex.replaceAll('[', '(').replaceAll(']', ')') });
const readable = ({ from, to, ...rest }) => ({ ...rest, from: from.map(round), to: round(to) });
let failed = 0;
const fail = (id, why) => {
  failed += 1;
  console.log(`${id}: ${why}`);
};

for (const name of ['algebra-signs', 'algebra-equations']) {
  const slips = read(name).filter((s) => s.verdict === 'slip');
  for (const { id, step, proof } of slips) {
    const problems = proofProblems({ step: readable(step), proof });
    if (problems.length) fail(id, problems.join('; '));
  }
  console.log(`${name}: ${slips.length} proofs`);
}

const traps = read('stay-quiet').filter((s) => s.tempting);
for (const { id, step, tempting } of traps) {
  if (!proofProblems({ step, proof: tempting }).length) fail(id, 'the false proof was accepted');
}
console.log(`stay-quiet: ${traps.length} false proofs`);
console.log(`${failed} wrong`);
process.exitCode = failed ? 1 : 0;
