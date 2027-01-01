# Handwriting reader

Turns the strokes of one handwritten line of math into LaTeX, and links each symbol to the strokes it came from. It runs on the device: nothing is sent anywhere, and there is no Python in the app.

It is [MathNote OCR](https://github.com/YonatanNemtsov/mathnote-ocr) by Yonatan Nemtsov, rewritten in Rust. [Decision 8](../docs/adr/0008-handwriting-reader-in-plain-rust.md) says why.

## How it reads a line

1. **Group.** It tries joining nearby strokes and asks a small model what each group looks like. Two crossing strokes might be an `x`, or `+`.
2. **Arrange.** A second model looks at a few neighboring symbols at a time and votes on how they relate: "2 is above and right of x", "this is under that bar".
3. **Decide.** It builds the arrangement that agrees best with the votes. A third model gives a second opinion on hard cases, such as whether a bar is a minus or a fraction.
4. **Write.** It turns the arrangement into LaTeX.

## Try it

Needs [Rust](https://rustup.rs), Python 3 and, for the browser test, Node 22. Run these inside `reader/`.

```sh
python3 tools/get_mathnote.py --samples       # downloads the weights and 285 test expressions into data/
cargo test --release
cargo run --release --bin score -- data/samples/mathnote --list

cargo build --release --target wasm32-unknown-unknown
node --test web/reader.test.mjs
```

`data/` is ignored by git. Never commit it: it holds handwriting.

## What a reading doesn't tell you

- **Strokes can be left out.** The reader may skip strokes it can't explain. Any stroke that no symbol lists was not read, so don't use that line to check math. `Reading::unread` finds them.
- **`score` is not a promise.** It says how sure the reader is of one symbol's shape. It says nothing about whether the symbol is in the right place.

## The score

`score` reads every page in a folder and compares each line's reading with the LaTeX saved on that page. To score new handwriting, put Nibla pages in a folder whose lines have the right LaTeX in `reading.latex`, and pass that folder. A line counts only if a person has checked it: it has no `reader`, or it has an `original` because the writer corrected it, or every symbol is `settled`. Otherwise a reader would be marked against its own guesses.

On MathNote's own 285 expressions, 2026-12-27:

| | |
| --- | --- |
| Lines read exactly right | 169 (59.3%) |
| Right if lookalikes count, such as `x` for `\times` or `s` for `S` | 202 (70.9%) |
| Mistakes per 100 symbols, not counting symbols in the wrong place | 18.6 |

**Expect worse on real notes.** The two models that arrange symbols were trained on these same expressions, and the size that lines are scaled to was chosen on them too. Many are also random symbols and not real math, which pulls the other way. Only new handwriting from people who weren't in the training data will give an honest score.

## Use another model

Everything outside `src/mathnote/` knows only the `Reader` trait in `src/lib.rs`. Write a new type that implements it, with a `load(&[u8])` like MathNote's, and give it another name in `made_by`, which is saved with every reading. Then change `Model` in `src/ffi.rs`, which the iPad app and the Chrome site both use, and the line that loads MathNote in `src/bin/score.rs`.

Strokes arrive with only their positions, because MathNote needs nothing else. Pages also save the time and force of each point, so add those to `Stroke` if a new model wants them.

## Files

- `src/lib.rs`: the `Reader` trait and what a reading holds
- `src/mathnote/`: MathNote in Rust. `mod.rs` lists where it differs from the original
- `src/score.rs`, `src/bin/score.rs`: the score
- `src/page.rs`: finds strokes and lines in a saved Nibla page
- `src/ffi.rs`: the door for JavaScript, which `web/reader.mjs` wraps. The iPad app comes in through `LineReader` in `../core/swift/src/lib.rs`
- `tools/get_mathnote.py`: gets the weights. `tools/original_answers.py`: runs the original, to compare with
