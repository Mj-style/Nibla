# Handwriting handoff

**Written:** 2026-12-27, by the thread "Run MathNote without Python".

**Works:** MathNote OCR runs as plain Rust in [reader/](../reader/README.md), with no Python. It gives the original's answer on 282 of 285 test expressions; one of the other three is a deliberate fix. It reads a line in Chrome 159, and its readings pass the checks in the shared formats. A score tool measures how well any reader does.

**Broken or unsure:**

- **The scores are too kind.** 58.6% of lines are exactly right, but MathNote was trained on those same expressions. See the README.
- It has never run on an iPad. The iPad library builds, and that is all we know.
- MathNote confuses twins: `\times` and `x`, `0` and `o`, `S` and `s`, `C` and `c`. It always picks the common one. The size and place of a symbol, or the rest of the line, would have to decide.
- Made-up strokes with sharp corners, such as a plain 7, are often misread, by the original as well. It may do worse on people whose writing differs from the author's.
- 82 of 285 readings are not math that Compute Engine accepts. Many test expressions are random symbols, so we can't tell yet how often this happens in real notes.
- The reader takes one line at a time. Nothing yet decides which strokes make a line.
- A usual line takes about 20 ms in the browser build, the slowest test line about 0.3 s, and a scribble of 80 strokes about 0.9 s, all on a cloud computer. Run it off the main thread.
- The author's reply about the license of the weights is [still unread](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1). GitHub's page couldn't be fetched from here. Read it before shipping the weights.

**Next:** score it on real handwriting, collected with the [consent form](../docs/handwriting-consent.md), before building version 13.

**Skills to use:** `tdd`, `diagnosing-bugs`.
