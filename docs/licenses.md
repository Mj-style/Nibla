# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy | Checking answers in tests only | BSD-3-Clause | To confirm before use |
| MathNote OCR code, commit `410741e` (0.2.1) | Handwriting reader, rewritten in Rust in `reader/` | Apache-2.0, [notice](licenses/mathnote-ocr.txt) | Checked in its repository, 2026-12-27. The app must show the notice |
| MathNote OCR weights: `v9_combined`, `mixed_v10` (tree_subset and tree_gnn) | Handwriting reader | Apache-2.0, as part of the package the author publishes. Not confirmed separately | The [PyPI package](https://pypi.org/project/mathnote-ocr/0.2.1/) says Apache-2.0 and holds these exact files, 2026-12-27. The author's reply to [our question](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1) must be read before a version ships them. Downloaded when needed, never committed |
| MathNote OCR training data | We use its 285 handwritten expressions to test the reader | Apache-2.0, as part of its repository. Not confirmed separately | Same open question. Its scripts name only generated examples and handwriting in its own repository, not CROHME or MathWriting. Never committed |
| Pillow 13.0.0 | `reader/src/mathnote/draw.rs` follows its drawing steps | MIT-CMU, [notice](licenses/pillow.txt) | Checked in its source package, 2026-12-27. The app must show the notice |
| libm 0.2.16 | Math functions in the reader | MIT, with parts from others, [notice](licenses/libm.txt) | Checked in the crate, 2026-12-27. The app must show the notice |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON in the reader | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| Smaller crates that those bring in | Parts of the reader | MIT, Apache-2.0 or Unlicense, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-27. The app must show their notices, and those of serde |
| Handy | Ideas for lecture recording, no code used yet | MIT | Checked in its repository, 2026-12-27 |
| MathWriting | Not used | Non-commercial | Ruled out |
| CROHME | Not used | CC BY-NC-SA 3.0 | Ruled out |
