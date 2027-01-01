# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Finds derivatives and integrals in `math/`, and checks the shared formats in tests | MIT | Checked on npm, 2026-12-27, and in the installed package, 2026-12-28. The app must show the notice |
| complex.js 2.4.3, @arnog/colors 0.8.2 | Installed along with Compute Engine | MIT | Checked in the installed packages, 2026-12-28. The app must show the notices. @arnog/colors says MIT in its package file but comes without the license text |
| Code from other projects, rewritten inside Compute Engine 0.238.0: SymPy, Fungrim, Richardson.jl, enumeratio | In the calculator bundle: equations in whole numbers, facts about functions, limits with numbers, and the Hurwitz zeta and Lerch functions | BSD-3-Clause, [notice](licenses/sympy.txt). MIT, [notice](licenses/fungrim.txt). MIT, [notice](licenses/richardson-jl.txt). WTFPL, [notice](licenses/enumeratio.txt) | Compute Engine's source and our bundle checked, 2026-12-29. Each text comes from its own project. enumeratio's main repository has no license file, so its text is from the same author's `hopf`, which holds the zeta code. The app must show the notices |
| opensymbolicrules-ts, rewritten inside Compute Engine 0.238.0 | In the calculator bundle: splitting whole numbers into primes | MIT, as Compute Engine's source says, [notice](licenses/opensymbolicrules-ts.txt) | **Text not confirmed**, 2026-12-29: we couldn't find the project |
| PCG3D and numbers from Cephes, inside Compute Engine 0.238.0 | In the calculator bundle: random numbers and Fresnel integrals | **Not confirmed**, [what we know](licenses/compute-engine-unconfirmed.txt) | Compute Engine names no license for them, 2026-12-29. Ask its author or a lawyer before the app ships |
| Links in Compute Engine's prime number code | Two web pages it points to: Rosetta Code, and [prime-factor](https://github.com/Fairglow/prime-factor), which is LGPL-2.1 | **Not confirmed** | The source gives links but doesn't say that it copied anything, 2026-12-29. Ask its author before the app ships |
| esbuild 0.28.2, with its program for each kind of computer (`@esbuild/…`) | Puts `math/` into two files while building. Only a few small helper lines of it end up in those files | MIT | Checked on npm, 2026-12-28. The notice goes in the notices file beside each bundle |
| SymPy 1.14.0, with mpmath 1.3.0 | Making and checking the test sets, and checking the calculator in tests | BSD-3-Clause | Checked in the installed packages, 2026-12-27 |
| MathNote OCR code, commit `410741e` (0.2.1) | Handwriting reader, rewritten in Rust in `reader/` | Apache-2.0, [notice](licenses/mathnote-ocr.txt) | Checked in its repository, 2026-12-27. The app must show the notice. In the iPad app's library since 2026-12-31 |
| MathNote OCR weights: `v9_combined`, `mixed_v10` (tree_subset and tree_gnn) | Handwriting reader | Apache-2.0, [notice](licenses/mathnote-ocr.txt) | [The author confirmed](https://github.com/YonatanNemtsov/mathnote-ocr/issues/1) that these three may be used, redistributed and built into an app under Apache-2.0, and that no outside data trained them. MananJ passed the reply on, 2026-12-28. `reader/tools/get_mathnote.py` downloads exactly these three, checked by fingerprint, and the [PyPI package](https://pypi.org/project/mathnote-ocr/0.2.1/) holds the same files. The app must show the notice |
| MathNote OCR training data | We use its 285 handwritten expressions, and the symbols in them, to test the MathNote reader and to train our own | Apache-2.0 | Confirmed in the same reply: the author wrote the handwriting and generated the rest. Never committed, because handwriting stays out of this repository |
| Pillow 13.0.0 | `reader/src/mathnote/draw.rs` follows its drawing steps | MIT-CMU, [notice](licenses/pillow.txt) | Checked in its source package, 2026-12-27. The app must show the notice. In the iPad app's library since 2026-12-31 |
| libm 0.2.16 | Math functions in the reader | MIT, with parts from others, [notice](licenses/libm.txt) | Checked in the crate, 2026-12-27. The app must show the notice. In the iPad app's library since 2026-12-31 |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON in the reader | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| Smaller crates that those bring in | Parts of the reader | MIT, Apache-2.0 or Unlicense, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-27. The app must show their notices, and those of serde |
| Handy | Ideas for lecture recording, no code used yet | MIT | Checked in its repository, 2026-12-27 |
| GitHub's own build steps (`checkout`, `upload-artifact`, `download-artifact`, `upload-pages-artifact`, `deploy-pages`) | Automatic builds, not shipped in the app | MIT | Checked in their repositories, 2026-12-27 |
| Sideloadly | Installs test builds from Windows, not shipped in the app | Closed source, free to use | Checked on its site, 2026-12-27 |
| MathWriting | Not used | Non-commercial | Ruled out |
| CROHME | Not used | CC BY-NC-SA 3.0 | Ruled out |
| [UJI Pen Characters, version 2](https://archive.ics.uci.edu/dataset/177), by F. Prat, M. Castro, D. Llorens, A. Marzal and J. Vilar | Training our own handwriting reader: 6,000 of its 11,640 letters, digits and signs. Some of the rest are for testing it | CC BY 4.0 | Checked on its page, 2026-12-29. The app must credit it, link the license and say if we changed the data. Never committed |
| [HWRT database of handwritten symbols](https://zenodo.org/records/50022), by Martin Thoma | Training our own handwriting reader: 90,358 of its 168,233 drawings, which cover 369 symbols. Some of the rest are for testing it. About 90% come from [Detexify](https://github.com/kirel/detexify-data) | ODbL 1.0 | License and the 90% checked on its page, 2026-12-29. The page gives no totals, so we counted the drawings and symbols in the download. Commercial use is allowed. The app must show this notice, with both links: "Contains information from [HWRT database of handwritten symbols](https://zenodo.org/records/50022), which is made available here under the [Open Database License (ODbL)](https://opendatacommons.org/licenses/odbl/1-0/)." **Not settled:** whether the rule to share changed data under the same license reaches a reader trained on it, and whether we must offer people our changed copy of the data. Ask a lawyer before the app ships. Never committed |
| ajv 8.21.0 | Checks the shared formats in tests only | MIT, with one BSD-3-Clause part (fast-uri) | Checked in the installed packages, 2026-12-27 |
| rusqlite 0.44.0, with libsqlite3-sys 0.41.0 | Talks to the database | MIT | Checked in the crates, 2026-12-27 |
| SQLite (inside libsqlite3-sys) | The database | Public domain | Stated in its source code, 2026-12-27 |
| flate2 1.1.11 | Compresses strokes | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| serde 1.0.230, serde_json 1.0.157 | Reads and writes JSON | MIT or Apache-2.0 | Checked in the crates, 2026-12-27 |
| sha2 0.11.3 | Names stored PDFs and images by their SHA-256 fingerprint | MIT or Apache-2.0 | Checked in the crate, 2026-12-28 |
| uuid 1.30.0 | Makes ids | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| tempfile 3.27.0 | Tests only | MIT or Apache-2.0 | Checked in the crate, 2026-12-27 |
| Smaller crates that those bring in | Parts of the core | MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0 and is only used while building | Checked with `cargo tree --format '{p} {l}'`, 2026-12-28 |
| UniFFI 0.33.0 (`uniffi` and the `uniffi_*` crates) | Writes the link between Swift and Rust. Part of it is inside the app | MPL-2.0 | Checked in the crates and its repository, 2026-12-27. See the note below |
| Smaller crates that UniFFI brings in | Mostly tools used while building | MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0, and target-lexicon, which is Apache-2.0 with an LLVM exception | Checked with `cargo tree -p nibla-swift --all-features`, 2026-12-27 |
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

**What MPL-2.0 asks of us.** It covers UniFFI's own files, not ours, so Nibla stays Apache-2.0 and could still charge. We must:

- tell people who get the app that it contains UniFFI, and where its source is: [github.com/mozilla/uniffi-rs](https://github.com/mozilla/uniffi-rs)
- publish our version of any UniFFI file we change. We haven't changed any

MIT, Apache-2.0 and Zlib ask for something similar: their license texts have to come with the app. The app has no license screen yet, and every tagged version is public on the Releases page. So **add the license texts before tagging any version that contains the core.** This is our own reading, not a lawyer's.
