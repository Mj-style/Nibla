# What we measure on the first iPad

Nibla has not run on an iPad yet. Our speeds come from laptops and cloud computers. This page says what we measure on the first real iPad, what counts as a pass and what we do if it fails. **The pass marks are agreed before anyone sees a result, and don't change afterwards to fit one.**

Marks followed by **(S)** are suggestions, waiting for MananJ's yes. The others already stand in our [plan](plan.md) or handoffs.

## How

- Use a release build on a real iPad, not the simulator. Write down the iPad model, iPadOS version, app version and battery level. Unplug it.
- A hidden test page in the app runs everything except the filmed test, and shows each number beside its mark. Use only made-up ink and the public test sets.
- Run each timed test 20 times. "Usual" is the middle result, "worst" is the slowest.
- Memory is what iPadOS counts against the app, before, at its highest and 10 seconds after.
- Do it all four ways:
  1. **Cold start:** restart the iPad, then open the app. The first result counts alone, not as one of the 20.
  2. **Second run:** again, without closing the app. Memory may end at most 10 MB higher than after the first run (S).
  3. **Low Power Mode:** times may be twice the mark (S). Lost ink and wrong answers are never allowed.
  4. **Split screen:** beside Safari, with the normal marks.

## Pen

| What | How | Pass | If it fails |
| --- | --- | --- | --- |
| Delay between the pen and its ink | Film 10 fast strokes at 240 frames a second and count frames | Usual 40 ms, worst 60 ms (S) | Draw the newest points straight away, with Apple's predicted points. If that isn't enough, try PencilKit for the wet ink. No other pen features until it passes |
| Our own work for each screen refresh while writing | Timer in the app, on a page with 500 strokes | 99 of 100 under 8 ms (S) | Find the slowest part, and draw finished ink once instead of every time |
| Lost strokes | 10 minutes of fast writing, count pen-downs and saved strokes | 0 lost | Stop and fix it before anything else |

## Saving while drawing

A cloud computer took 0.01 ms to hand a stroke over and 0.4 ms to save it ([decision 5](adr/0005-a-library-is-one-database.md)).

| What | How | Pass | If it fails |
| --- | --- | --- | --- |
| The pen waits for a stroke to be handed over | Save 1,000 strokes while ink is being drawn | Worst 1 ms (S) | Hand strokes over from another thread |
| The stroke is on the disk | The same 1,000 strokes | Usual 10 ms, worst 100 ms (S) | Save a few strokes together, but at least once a second |
| Ink lost by a force quit | Force-quit while writing, 10 times | At most the last second | Stop and fix it before anything else |
| A full page of 500 strokes opens | Open it 20 times (19 ms on the cloud computer) | Usual 100 ms (S) | Show a picture of the page first, then load the ink |

## Math inside JavaScriptCore

JavaScriptCore is Apple's engine for running JavaScript in an app. We expect it to be slower there than in a browser, because apps normally can't use its fastest mode. There are two bundles: the checker, and the calculator with Compute Engine. Loading Compute Engine takes about 0.3 seconds on a laptop, and makes the app about 7 MB bigger ([decision 9](adr/0009-compute-engine-finds-we-check.md)).

| What | How | Pass | If it fails |
| --- | --- | --- | --- |
| Checker bundle loads | From nothing to its first verdict | 0.5 s (S) | Load it when a page opens, before it's needed |
| Calculator bundle loads | From nothing to the answer of 2+3 | 1.5 s (S) | Load Compute Engine only for lines with calculus |
| Ordinary typed math | 200 problems from `testsets/problems` | Usual 0.1 s, 95 of 100 under 0.5 s (S) | Try the same bundle in a hidden web view, which may use the fast mode. Then speed up the slowest kinds |
| Checking a step | 200 steps from `testsets/steps` | Usual 0.1 s, 95 of 100 under 0.5 s (S) | The same |
| The slowest problems | The "stays fast" problems in `math/test`, such as the 4x4 matrix of roots | Each gives an answer or gives up within 6 s (S) | Lower the step limit on the iPad, and list which answers that costs |
| Right answers | Compare all of the above with Node on a computer | 0 different. 0 lines refused only because the 5 seconds ran out (S) | A different answer stops the release. For refusals, make the work smaller before making the time longer |
| Memory | Both bundles loaded, highest during the tests | 150 MB more than without them (S) | Unload the calculator when it isn't used |

## Handwriting reader

The reader is plain Rust, and its weights are one 4.9 MB file ([decision 8](adr/0008-handwriting-reader-in-plain-rust.md)). In the browser build on a cloud computer, a usual line takes about 20 ms, the slowest test line 0.3 s and a scribble of 80 strokes 0.9 s.

| What | How | Pass | If it fails |
| --- | --- | --- | --- |
| The weights load | From nothing to the first reading | 0.3 s (S) | Load them when a page opens, off the main thread |
| Reading a line | The reader's saved test lines | Usual 50 ms, worst 0.5 s (S) | Find the slowest of its three models and speed that up. If it's still over, try Core ML for that model |
| A scribble of 80 strokes | One made-up line | 1.5 s (S), and the pen marks above still pass meanwhile | Give up earlier and say the line can't be read |
| The same readings | Compare with the browser build on the same lines | 0 different | Stop and find out why before using any reading |
| Memory | Highest while reading the test lines | 50 MB more than without it (S) | Free what each line used before reading the next |

## Afterwards

Write the results in a new file beside this one, with the date and every failure. If one part crashes, still report the others. A failed mark becomes a task before anything is built on that part. To change a mark, write down why and get MananJ's yes, then measure again.
