# The step checker

Decides whether one line of algebra follows from the lines before it. It never guesses: a step is wrong only when exact numbers prove it.

```js
import { check, checkLine } from './check.mjs';

check({ from: [{ line: idA, latex: '2(x-3)=10' }], to: { line: idB, latex: '2x+6=10' } });
// { verdict: 'slip', hint: { reason: 'sign', size: 'tiny', parts: [{ line: idB, at: [3, 4] }], fix: '2x-6=10',
//     proof: { values: { x: '8' }, from: [[['10', '10']]], to: [['22', '10']] }, … } }

checkLine(page, lineId); // finds the step on a page first
```

Steps, pages and hints are in the [shared formats](../../../formats/README.md). The answer is `holds`, `unsure` or `slip`, and only a slip has a hint. An unexpected error inside the checker also gives `unsure`, so that a bug never stops the writer. Pass `{ onError }` to hear about it.

An iPad's JavaScript may have no `crypto.randomUUID`, so pass `{ newId }` there, a function that gives a new id each time. Without either, `check` and `checkLine` throw a `MissingIdError` at once, for every step. They don't answer `unsure`, because then every slip would be missed and nobody would know. If `newId` gives anything but a text with something in it, such as a promise, a slip throws an `InvalidIdError`. The checker doesn't look for repeated ids. An error thrown by your own `newId` or `onError` comes back to you.

## How it decides

1. **Read** every line (`line.mjs`). If any line is unclear, the answer is `unsure`.
2. **Rule out** steps that can't be judged, such as an equation that adds a new letter (`cannotJudge` in `quiet.mjs`). These come from "When to answer unsure".
3. **Try to prove it right.** Solve the old lines (`solve.mjs`) and see whether every solution fits the new one.
4. **Look for habits** that are fine but look wrong, such as units, a full turn added to an angle, or a second inequality (`looksDeliberate` in `quiet.mjs`). Approximations, such as the first terms of a series, are in `series.mjs`.
5. **Try numbers** (`points.mjs`). Find numbers that make every old line true, then work out the new line with them, exactly. `solve.mjs` may suggest bad numbers, but they are always tested before they count. Beside an absolute value or a root, it tries numbers on both sides of where the inside changes sign. A number rounded to two or more figures counts as right if it is rounded correctly (half goes up) and the line before didn't have it already.
6. **Doubt it.** If the step is right in some sensible region, such as all positive numbers, or all numbers that give an absolute value the same sign, stay quiet (`rightSomewhere` in `quiet.mjs`).
7. **Explain** (`explain.mjs`). Turn one sign around, or two, and see whether the line comes right. That gives the `reason`, the `parts` and the `fix`. The `size` is `tiny` if changing one sign, in either line, or one number in the new line makes the step right, and `big` otherwise. An inequality with a wrong sign that also points the wrong way is `big`. A fix is given only if the checker proves it right.

The whole explanation has one limit on its work, as big as the one for the verdict. `{ explainSteps }` changes it. If it runs out, the step is still marked, because the proof came first. The hint then says less:

- `size` is left out, unless a small fix was already found. `big` would claim that no small fix exists. The app treats a missing size as `big`.
- `reason` is `other` if there were signs left to try.
- With several letters in an equation, step 7 also helps to tell a slip from a new equation. If it runs out before it can tell, the answer is `unsure`.

`page.mjs` finds the step on a page. It also looks at the rest of the page before it marks anything:

- **A condition**, such as x > 0, 0 < x < 5 or x ≠ 0, however it is written. `conditions` in `formats/latex.mjs` reads them. A condition on x also counts for x₁.
  - Conditions on lines of their own count together, but only those that some number between their edges meets at once. x > 0 and x < 0 are two problems or two cases, so each counts alone.
  - A condition that rules out every answer of the line before still excuses the step. Someone working in cases writes x ≥ 3, then x - 3 = 2x, and only later sees that this case has no answer. It costs slips: beside x > 0, a wrong step in an equation with only negative answers gets no mark.
  - n ∈ ℤ, ℕ or ℚ only explains a missing answer that isn't such a number. A set the checker can't read, such as {1, 2} or (0, 1) ∪ (2, 3), excuses every step with that letter.
- **A value**, such as a = 5, 5 = a or a = ±5. If it stands on a line of its own and the step uses that letter, the answer is `unsure`. `definitions` in `formats/latex.mjs` reads them, and `validate.mjs` uses the same rule to refuse a hint.
- **Another equation** that was put in, such as x² = x + 1. Something like x - 3 = 0 only counts if there is less x afterwards.
- **A reason for a missing answer**, when the new line gives one right answer of several: words such as "reject" or "positive", a root or logarithm of the letter, or the other answer written elsewhere.

All these other readings share one limit, again as big as the one for the verdict, so a long page can't add up to a long wait. If it runs out before every reading is checked, the answer is `unsure`, because the reading that explains the step may be among the rest.

[Decision 7](../../../docs/adr/0007-the-checker-stays-quiet-about-habits.md) explains steps 4 and 6 with examples.

## What the caller must do

- **Say what each line follows.** Two problems that use the same letter look like a slip. `follows` has to be empty where a new problem starts.
- **Wait until the line is finished.** `=x^{2}` could be the start of `=x^{2}+x-56`.
- **Not show the `fix`** until the writer asks for it.
- **Check the neighbors again** when a line is added. After x² = 4, the line x = 2 is a slip until x = -2 is written beside it.

`checkLine` answers `unsure` for handwritten lines, because versions 17 and 19 must first handle unfinished lines and misread symbols.

## Testing

`npm ci` in `formats/`, then `npm test` in `math/`. Every hint in the tests also goes through `formats/validate.mjs` and `formats/proof.mjs`, which redoes the proof in a different math engine.

`node tools/score-checker.mjs --list ../testsets/steps/algebra-signs.jsonl` shows how it does on a set of steps, and what it missed.
