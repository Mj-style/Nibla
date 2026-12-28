# Licenses

Check and record a license here before adding any code, model or dataset.

| Item | Use | License | Status |
| --- | --- | --- | --- |
| Compute Engine 0.238.0 | Math engine | MIT | Checked on npm, 2026-12-27 |
| SymPy 1.14.0, with mpmath 1.3.0 | Checking answers in tests only | BSD-3-Clause | Checked in the installed packages, 2026-12-27 |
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
| `frontend-design` skill | Instructions for agents, not part of the app | Apache-2.0 | Read at [c9308d8](https://github.com/anthropics/claude-plugins-official/tree/c9308d8f85c0dd11919e9c9620743e5246980241/plugins/frontend-design), 2026-12-28 |
| `design-critique` and `accessibility-review` skills, with `.claude/CONNECTORS.md` | Instructions for agents, not part of the app | Apache-2.0. Their license file has a few stray lines after the standard text, so we include the clean standard text | Read at [cda82fc](https://github.com/anthropics/knowledge-work-plugins/tree/cda82fc853026cda5cfac488ea6d931cf5c89859/design), 2026-12-28 |
| `ipados-design-guidelines` skill | Instructions for agents, not part of the app | MIT | Read at [571fd52](https://github.com/ehmo/platform-design-skills/tree/571fd52e2d9705253a73b8f919a424ff95ad5bbe/skills/ipados), 2026-12-28. No run of eight words matches the copy of Apple's guidelines kept there, which we did not take |
| `grill-me`, `grilling`, `grill-with-docs` and `domain-modeling` skills | Instructions for agents, not part of the app | MIT | Read at [a4351dd](https://github.com/mattpocock/skills/tree/a4351dd7ce7ab86cc94a183efb05abaccbae2470/skills), 2026-12-28 |
