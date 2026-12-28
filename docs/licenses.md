# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy 1.14.0, with mpmath 1.3.0 | Making and checking the test sets, and checking the calculator in tests | BSD-3-Clause | Checked in the installed packages, 2026-12-27 |
| MathNote OCR code, commit `410741e` (0.2.1) | Handwriting reader, rewritten in Rust in `reader/` | Apache-2.0, [notice](licenses/mathnote-ocr.txt) | Checked in its repository, 2026-12-27. The app must show the notice |
| MathNote OCR weights: `v9_combined`, `mixed_v10` (tree_subset and tree_gnn) | Handwriting reader | Apache-2.0, [notice](licenses/mathnote-ocr.txt) | [The author confirmed](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1) that these three may be used, redistributed and built into an app under Apache-2.0, and that no outside data trained them. MananJ passed the reply on, 2026-12-28. `reader/tools/get_mathnote.py` downloads exactly these three, checked by fingerprint, and the [PyPI package](https://pypi.org/project/mathnote-ocr/0.2.1/) holds the same files. The app must show the notice |
| MathNote OCR training data | We use its 285 handwritten expressions to test the reader | Apache-2.0 | Confirmed in the same reply: the author wrote the handwriting and generated the rest. Never committed, because handwriting stays out of this repository |
| Pillow 13.0.0 | `reader/src/mathnote/draw.rs` follows its drawing steps | MIT-CMU, [notice](licenses/pillow.txt) | Checked in its source package, 2026-12-27. The app must show the notice |
| libm 0.2.16 | Math functions in the reader | MIT, with parts from others, [notice](licenses/libm.txt) | Checked in the crate, 2026-12-27. The app must show the notice |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON in the reader | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| Smaller crates that those bring in | Parts of the reader | MIT, Apache-2.0 or Unlicense, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-27. The app must show their notices, and those of serde |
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
| pytest 9.2.0 | Runs the test set tools' own tests | MIT | Checked in the installed package, 2026-12-27 |
| ReportLab 5.2.0 | Makes the 500-page test PDF | BSD | Checked in the installed package, 2026-12-27 |
| Bitstream Vera fonts, from ReportLab | Inside the test PDF | Bitstream Vera, free to embed and share | Checked in the installed package, 2026-12-27 |
| Pillow 13.0.0 | Draws the scanned pages in the test PDF | MIT-CMU | Checked in the installed package, 2026-12-27 |
| pypdf 7.4.2 | Checks the test PDF | BSD-3-Clause | Checked in the installed package, 2026-12-27 |
| charset-normalizer, pluggy, iniconfig | Installed along with ReportLab and pytest | MIT | Checked in the installed packages, 2026-12-27 |
| Pygments, packaging | Installed along with pytest | BSD-2-Clause, and Apache-2.0 or BSD-2-Clause | Checked in the installed packages, 2026-12-27 |
| Poppler | Draws PDF pages in one check. Not installed by our code or shipped | GPL-2.0 or later | Checked in the Ubuntu package, 2026-12-27 |
| Test sets in `testsets/` | Tests only | Apache-2.0, ours | Generated for Nibla. No textbook or dataset was copied |
| `frontend-design` skill | Instructions for agents, not part of the app | Apache-2.0 | Read at [c9308d8](https://github.com/anthropics/claude-plugins-official/tree/c9308d8f85c0dd11919e9c9620743e5246980241/plugins/frontend-design), 2026-12-28 |
| `design-critique` and `accessibility-review` skills, with `.claude/CONNECTORS.md` | Instructions for agents, not part of the app | Apache-2.0. Their license file has a few stray lines after the standard text, so we include the clean standard text | Read at [cda82fc](https://github.com/anthropics/knowledge-work-plugins/tree/cda82fc853026cda5cfac488ea6d931cf5c89859/design), 2026-12-28 |
| `ipados-design-guidelines` skill | Instructions for agents, not part of the app | MIT | Read at [571fd52](https://github.com/ehmo/platform-design-skills/tree/571fd52e2d9705253a73b8f919a424ff95ad5bbe/skills/ipados), 2026-12-28. No run of eight words matches the copy of Apple's guidelines kept there, which we did not take |
| `grill-me`, `grilling`, `grill-with-docs` and `domain-modeling` skills | Instructions for agents, not part of the app | MIT | Read at [a4351dd](https://github.com/mattpocock/skills/tree/a4351dd7ce7ab86cc94a183efb05abaccbae2470/skills), 2026-12-28 |
