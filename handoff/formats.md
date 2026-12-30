# Formats handoff

**Written:** 2026-12-27, by the formats thread.

**Works:** the page, line and hint formats in [formats/](../formats/README.md), with example files, a validator, a tool that redoes the math in a proof, and tests. Four reviewers checked it, and their main findings were ways the proof rules could mark correct work wrong. Those are fixed. The reason for JSON is in [decision 4](../docs/adr/0004-pages-are-readable-json.md).

**Margin line:** plain paper can have one since 2026-12-28. The core needed no new code, because it keeps paper as it came. The iPad's trial page is always blank white and draws no paper. Version 4 must draw the pattern and the margin line, and give new pages the `paper` from [lined-with-margin.json](../formats/examples/lined-with-margin.json).

**Broken or unsure:**

- Where ruled lines sit and how thick they are comes from the Chrome viewer's first guess. If the screen design changes it, change the README, the viewer and the iPad app together.
- The blue, the red, the spacing and the margin's position in `lined-with-margin.json` are first guesses. MananJ picks the real ones when the app shows them.
- Ink sizes were measured on made-up strokes, not real handwriting.
- Calculated answers can carry conditions (`assuming`), added on 2026-12-27 for the calculator. A step copies them so the checker sees them.
- `formats/proof.mjs` handles equations, inequalities, `\lor` and systems. It rejects derivatives, integrals and limits, and cannot compare matrices yet.
- Compute Engine misreads `\pm`, `a(b+c)` and cross products without reporting an error. The math team must handle these first.
- Proofs for integral and ODE steps (versions 34 and 36) may need more than numbers for each variable. Extend `proof` then.

**Next:** nothing until a team needs a change. Change the schema, an example, the tests and the README together, and tell the other teams.

**Skills to use:** none needed.
