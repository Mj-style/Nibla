# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy | Checking answers in tests only | BSD-3-Clause | To confirm before use |
| MathNote OCR code | Handwriting reader | Apache-2.0 | Checked in its repository, 2026-12-27 |
| MathNote OCR weights and training data | Handwriting reader | Unclear | [Open question to the author](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1), reply not read |
| Handy | Ideas for lecture recording, no code used yet | MIT | Checked in its repository, 2026-12-27 |
| GitHub's own build steps (`checkout`, `upload-artifact`, `download-artifact`, `upload-pages-artifact`, `deploy-pages`) | Automatic builds, not shipped in the app | MIT | Checked in their repositories, 2026-12-27 |
| Sideloadly | Installs test builds from Windows, not shipped in the app | Closed source, free to use | Checked on its site, 2026-12-27 |
| MathWriting | Not used | Non-commercial | Ruled out |
| CROHME | Not used | CC BY-NC-SA 3.0 | Ruled out |
| ajv 8.21.0 | Checks the shared formats in tests only | MIT, with one BSD-3-Clause part (fast-uri) | Checked in the installed packages, 2026-12-27 |
| rusqlite 0.44.0, with libsqlite3-sys 0.41.0 | Talks to the database | MIT | Checked in the crates, 2026-12-27 |
| SQLite (inside libsqlite3-sys) | The database | Public domain | Stated in its source code, 2026-12-27 |
| flate2 1.1.11 | Compresses strokes | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| uuid 1.30.0 | Makes ids | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| tempfile 3.27.0 | Tests only | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| Smaller crates that those bring in | Parts of the core | MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-27 |
| UniFFI 0.33.0 (`uniffi` and the `uniffi_*` crates) | Writes the link between Swift and Rust. Part of it is inside the app | MPL-2.0 | Checked in the crates and its repository, 2026-12-27. See the note below |
| Smaller crates that UniFFI brings in | Mostly tools used while building | MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0, and target-lexicon, which is Apache-2.0 with an LLVM exception | Checked with `cargo tree -p nibla-swift --all-features`, 2026-12-27 |

**What MPL-2.0 asks of us.** It covers UniFFI's own files, not ours, so Nibla stays Apache-2.0 and could still charge. We must:

- tell people who get the app that it contains UniFFI, and where its source is: [github.com/mozilla/uniffi-rs](https://github.com/mozilla/uniffi-rs)
- publish our version of any UniFFI file we change. We haven't changed any

MIT, Apache-2.0 and Zlib ask for something similar: their license texts have to come with the app. The app has no license screen yet, and every tagged version is public on the Releases page. So **add the license texts before tagging any version that contains the core.** This is our own reading, not a lawyer's.
