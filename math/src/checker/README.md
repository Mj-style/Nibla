# The step checker

Decides whether one line of algebra follows from the lines before it. It never guesses: a step is wrong only when exact numbers prove it.

```js
import { check, checkLine } from './check.mjs';

check({ from: [{ line: idA, latex: '2(x-3)=10' }], to: { line: idB, latex: '2x+6=10' } });
// { verdict: 'slip', hint: { reason: 'sign', parts: [{ line: idB, at: [3, 4] }], fix: '2x-6=10',
//     proof: { values: { x: '8' }, from: [[['10', '10']]], to: [['22', '10']] }, … } }

checkLine(page, lineId); // finds the step on a page first
```

Steps, pages and hints are in the [shared formats](../../../formats/README.md). The answer is `holds`, `unsure` or `slip`, and only a slip has a hint. An iPad's JavaScript may have no `crypto.randomUUID`, so pass `{ newId }` there to make the hint's id.

## How it decides

1. **Read** every line (`line.mjs`). If any line is unclear, the answer is `unsure`.
2. **Rule out** steps that can't be judged, such as an equation that adds a new letter (`cannotJudge` in `quiet.mjs`). These are the rules in "When to answer unsure".
3. **Try to prove it right.** Solve the old lines (`solve.mjs`) and see whether every solution fits the new one.
4. **Look for habits** that are fine but look wrong, such as rounding 2/3 to 0.67 (`looksDeliberate` in `quiet.mjs`). [Decision 7](../../../docs/adr/0007-the-checker-stays-quiet-about-habits.md) lists them.
5. **Try to prove it wrong.** Find numbers that make every old line true, then work out the new line with them, exactly. `solve.mjs` may suggest bad numbers, but they are always tested before they count.
6. **Explain** (`explain.mjs`). Turn one sign around, or two, and see whether the line comes right. That gives the `reason`, the `parts` and the `fix`. A fix is given only if the checker proves it right.

With several letters, a slip must show up whichever letter is solved for, and for big numbers as well as small ones. That is what keeps it quiet about dividing by a letter, or about |x-3| = x-3.

## What the caller must do

- **Say what each line follows.** Two problems that use the same letter look like a slip. `follows` has to be empty where a new problem starts.
- **Wait until the line is finished.** `=x^{2}` could be the start of `=x^{2}+x-56`.
- **Not show the `fix`** until the writer asks for it.
- **Check the neighbors again** when a line is added. After x² = 4, the line x = 2 is a slip until x = -2 is written beside it.

`checkLine` answers `unsure` for handwritten lines, because versions 17 and 19 must first handle unfinished lines and misread symbols.

## Testing

`npm ci` in `formats/`, then `npm test` in `math/`. Every hint in the tests also goes through `formats/validate.mjs` and `formats/proof.mjs`, which redoes the proof in a different math engine.

`node tools/score-checker.mjs --list ../testsets/steps/algebra-signs.jsonl` shows how it does on a set of steps, and what it missed.
