# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy 1.14.0, with mpmath 1.3.0 | Making and checking the test sets, and checking the calculator in tests | BSD-3-Clause | Checked in the installed packages, 2026-12-27 |
| MathNote OCR code | Handwriting reader | Apache-2.0 | Checked in its repository, 2026-12-27 |
| MathNote OCR weights and training data | Handwriting reader | Unclear | [Open question to the author](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1), reply not read |
| Handy | Ideas for lecture recording, no code used yet | MIT | Checked in its repository, 2026-12-27 |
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
| pytest 9.2.0 | Runs the test set tools' own tests | MIT | Checked in the installed package, 2026-12-27 |
| ReportLab 5.2.0 | Makes the 500-page test PDF | BSD | Checked in the installed package, 2026-12-27 |
| Bitstream Vera fonts, from ReportLab | Inside the test PDF | Bitstream Vera, free to embed and share | Checked in the installed package, 2026-12-27 |
| Pillow 13.0.0 | Draws the scanned pages in the test PDF | MIT-CMU | Checked in the installed package, 2026-12-27 |
| pypdf 7.4.2 | Checks the test PDF | BSD-3-Clause | Checked in the installed package, 2026-12-27 |
| charset-normalizer, pluggy, iniconfig | Installed along with ReportLab and pytest | MIT | Checked in the installed packages, 2026-12-27 |
| Pygments, packaging | Installed along with pytest | BSD-2-Clause, and Apache-2.0 or BSD-2-Clause | Checked in the installed packages, 2026-12-27 |
| Poppler | Draws PDF pages in one check. Not installed by our code or shipped | GPL-2.0 or later | Checked in the Ubuntu package, 2026-12-27 |
| Test sets in `testsets/` | Tests only | Apache-2.0, ours | Generated for Nibla. No textbook or dataset was copied |
