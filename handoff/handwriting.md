# Handwriting handoff

**Written:** 2026-12-27, by the thread "Run MathNote without Python".

**Works:** MathNote OCR runs as plain Rust in [reader/](../reader/README.md), with no Python. It gives the original's answer on 284 of 285 test expressions, and the other is a deliberate fix. A reviewer made 1,120 more lines from them, and 97.6% matched. Every difference had a known cause, and most are fixed or listed in `reader/src/mathnote/mod.rs`. It reads a line in Chrome 159, and its readings pass the checks in the shared formats. A score tool measures how well any reader does.

**License:** settled. [The author confirmed](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1) that the three weight files we use are Apache-2.0, so a version may ship them with the notice in `docs/licenses/mathnote-ocr.txt`.

**Broken or unsure:**

- **The scores are too kind.** 59.3% of lines are exactly right, but MathNote was trained on those same expressions. See the README.
- **Fractions inside fractions are mostly read wrong.** We stacked single letters and digits from the test handwriting. A plain fraction came out right about 86 times in 100, but one inside another only 20 to 26 times. The original has the same weakness, and sometimes lost half the line without a sign. Ours now keeps every symbol, but often in the wrong place. The checker must not trust these lines yet.
- A reading can leave out strokes. If any stroke of a line is in no symbol, treat the line as `unsure`.
- When a line is read again, nothing yet keeps the symbols the writer has `settled`, as the shared formats ask. That belongs to whoever saves the new reading.
- It has never run on an iPad. It is in the app's library as `LineReader`, and reads a made-up line on a simulated one, but no screen uses it and the app doesn't contain the weights yet.
- MathNote confuses twins: `\times` and `x`, `0` and `o`, `S` and `s`, `C` and `c`. It always picks the common one. The size and place of a symbol, or the rest of the line, would have to decide.
- Made-up strokes with sharp corners, such as a plain 7, are often misread, by the original as well. The author wrote all of the handwriting it was trained on, so it may do worse on everyone else's.
- About 80 of the 285 readings are not math that Compute Engine accepts. Many test expressions are random symbols, so we can't tell yet how often this happens in real notes.
- The reader takes one line at a time. Nothing yet decides which strokes make a line.
- A usual line takes about 20 ms in the browser build, the slowest test line about 0.3 s, and a scribble of 80 strokes about 0.9 s, all on a cloud computer. Run it off the main thread.

**Our own reader:** we are also training one, which isn't in this repository. It replaces MathNote only if it scores higher on the same real handwriting. MananJ keeps the trained file private for now, so never publish it.

**Next:** score it on real handwriting, collected with the [consent form](../docs/handwriting-consent.md) once its wording is settled (nobody may sign the draft), before building version 13. Also run `formats/validate.mjs` on real readings in the automatic checks once the shared formats are merged. All 285 passed by hand.

**Skills to use:** `tdd`, `diagnosing-bugs`.
