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

`page.mjs` finds the step on a page. It also looks at the rest of the page before it marks anything: a condition such as x > 0, a value worked out elsewhere, or the other answer written further down. There are two limits on that work, each as big as the one for the verdict, so a long page can't add up to a long wait. One is shared by all the readings that count another line in, and one by all the conditions. If either runs out before everything is checked, the answer is `unsure`, because what explains the step may be among the rest.

A condition on the page excuses a step that is right for every number we try that meets it (`conditions.mjs`). When the usual numbers don't meet it, or don't show enough, we try numbers close to where the condition changes and between those places. A condition such as `y>2x+1` rules out no x, because there is always a y for it. So beside it, `x^{2}=4`, then `x=2` is still a slip. The rest of the rule:

- **Part of the condition can't be read**, such as words or a set. Then one number for which the step is right is enough, because that may be the number that matters. `(x-2)^{2}`, then `=x^{2}-4` is right only for 2, so it is `unsure` beside `x\in A`. Inequalities don't get this, because nearly every wrong one is right for some number.
- **A case without an answer.** An equation is excused if it has no answer that meets the condition, when the step only leaves out an answer or the line has a root or an absolute value. The same goes for an inequality with a root or an absolute value, or one that was multiplied by something whose sign the condition fixes, such as `x-3` beside `x<3`. An expression always has a value, so it is never a case without an answer.
- **Several conditions** count one by one, line by line, and all together. If no number meets them all, they belong to different problems and together they say nothing.
- **`x>0` and `x\ne0`**, with a plain letter in front, also follow an older and wider rule in `page.mjs`: any answer that meets the condition is excused.

An unlinked line that gives a letter a value, such as `a=5`, makes every step with that letter `unsure`, because the writer may have put the 5 in. An answer worked out in its own line, such as `2x=6\Rightarrow x=3`, belongs to that problem. It only excuses a step that comes right with that value put in.

`conditions` and `definitions` in `formats/latex.mjs` read the ways to write a condition or a value. `validate.mjs` uses the same `definitions`.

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
