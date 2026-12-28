# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy 1.14.0, with mpmath 1.3.0 | Checking answers in tests only | BSD-3-Clause | Checked in the installed packages, 2026-12-27 |
| MathNote OCR code | Handwriting reader | Apache-2.0 | Checked in its repository, 2026-12-27 |
| MathNote OCR weights and training data | Handwriting reader | Unclear | [Open question to the author](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1), reply not read |
| Handy | Ideas for lecture recording, no code used yet | MIT | Checked in its repository, 2026-12-27 |
| GitHub's own build steps (`checkout`, `upload-artifact`, `download-artifact`, `upload-pages-artifact`, `deploy-pages`) | Automatic builds, not shipped in the app | MIT | Checked in their repositories, 2026-12-27 |
| Sideloadly | Installs test builds from Windows, not shipped in the app | Closed source, free to use | Checked on its site, 2026-12-27 |
| MathWriting | Not used | Non-commercial | Ruled out |
| CROHME | Not used | CC BY-NC-SA 3.0 | Ruled out |
| ajv 8.21.0 | Checks the shared formats in tests only | MIT, with one BSD-3-Clause part (fast-uri) | Checked in the installed packages, 2026-12-27 |
| KaTeX 0.19.4 | Draws typed math on the Chrome site, shipped with it | MIT | Checked in the installed package, 2026-12-28 |
| KaTeX's fonts | The same | SIL Open Font License 1.1. Its terms: keep the notice inside each font file, and rename a font if we change it | Read from the font files, 2026-12-28 |
| commander 15.1.0 | Installed with KaTeX, not used or shipped | MIT | Checked in the installed package, 2026-12-28 |
| playwright-core 1.66.1 | Drives Chrome in the site's tests, not shipped | Apache-2.0 | Checked in the installed package, 2026-12-28 |
| rusqlite 0.44.0, with libsqlite3-sys 0.41.0 | Talks to the database | MIT | Checked in the crates, 2026-12-27 |
| SQLite (inside libsqlite3-sys) | The database | Public domain | Stated in its source code, 2026-12-27 |
| flate2 1.1.11 | Compresses strokes | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| uuid 1.30.0 | Makes ids | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| tempfile 3.27.0 | Tests only | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| Smaller crates that those bring in | Parts of the core | MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-27 |
