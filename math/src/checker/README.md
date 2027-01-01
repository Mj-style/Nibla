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
4. **Look for habits** that are fine but look wrong, such as units (`looksDeliberate` in `quiet.mjs`). Approximations, such as the first terms of a series, are in `series.mjs`.
5. **Try numbers** (`points.mjs`). Find numbers that make every old line true, then work out the new line with them, exactly. `solve.mjs` may suggest bad numbers, but they are always tested before they count.
6. **Doubt it.** If the step is right in some sensible region, such as all positive numbers, stay quiet (`rightSomewhere` in `quiet.mjs`).
7. **Explain** (`explain.mjs`). Turn one sign around, or two, and see whether the line comes right. That gives the `reason`, the `parts` and the `fix`. The `size` is `tiny` if changing one sign, in either line, or one number in the new line makes the step right, and `big` otherwise. An inequality with a wrong sign that also points the wrong way is `big`. A fix is given only if the checker proves it right.

The whole explanation has one limit on its work, as big as the one for the verdict. `{ explainSteps }` changes it. If it runs out, the step is still marked, because the proof came first. The hint then says less:

- `size` is left out, unless a small fix was already found. `big` would claim that no small fix exists. The app treats a missing size as `big`.
- `reason` is `other` if there were signs left to try.
- With several letters in an equation, step 7 also helps to tell a slip from a new equation. If it runs out before it can tell, the answer is `unsure`.

`page.mjs` finds the step on a page. It also looks at the rest of the page before it marks anything: a condition such as x > 0, a value worked out elsewhere, or the other answer written further down. All these other readings share one limit, again as big as the one for the verdict, so a long page can't add up to a long wait. If it runs out before every reading is checked, the answer is `unsure`, because the reading that explains the step may be among the rest.

**Conditions, however they are written** (`conditions.mjs`). After x² = 4, the line x = 2 leaves out -2. If `0<x` or `x\in(0,5]` stands elsewhere on the page, that is fine, so the answer is `unsure`. There is one rule: the step leaves out answers, adds none, and the conditions rule out every answer it leaves out. So it is only about equations in one letter, and these conditions excuse nothing else.

- A condition has to be about that letter alone. One on `x_{i}` counts for `x_{1}` too.
- A condition that also rules out an answer the step keeps explains nothing. If it belongs to this problem, the kept answer is wrong.
- A condition we can't read in full, such as `\ln x>0`, may rule out any answer.
- Each number in the new line stands for one old answer. After (2x - 3)(x - 2) = 0, x = 2 is not also 3/2 rounded to a whole number, so 3/2 is left out. A new number counts as an old answer rounded if it is off by less than one in its last digit, or by at most 2%. A whole number has to be within 2% of a fraction, because nobody rounds 5/4 to 1. Any other new number is an added answer.
- If we can't find every answer of the new line, the step keeps its verdict. For the old line, the answers we can find decide. So a left-out answer we can't find, such as the one near 1.67 in (x² - 4)(x³ - x - 3) = 0, stays hidden.
- A list such as `x\in\{2,3\}` may be a condition or the answers of another problem. It counts as answers if it follows an equation, or if all its numbers fit an equation elsewhere on the page.
- It can't tell which problem a condition belongs to. So a condition of another problem on the page can hide a forgotten answer.
- All the conditions on a page share one limit on their work, as big as the one for the other readings. If it runs out, the answer is `unsure`.

An older and wider rule in `page.mjs` still reads the plainest conditions, such as `x>0` and `x\ne0`. It may excuse other steps too.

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
