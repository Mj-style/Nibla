# Formats handoff

**Written:** 2026-12-27, by the formats thread.

**Works:** the page, line and hint formats in [formats/](../formats/README.md), with example files, a validator and tests. The reason for JSON is in [decision 4](../docs/adr/0004-pages-are-readable-json.md).

**Broken or unsure:**

- Ink sizes were measured on made-up strokes, not real handwriting.
- Compute Engine misreads `\pm`, `a(b+c)` and cross products without reporting an error. The math team must handle these first.
- Proofs for integral and ODE steps (versions 34 and 36) may need more than numbers for each variable. Extend `proof` then.

**Next:** nothing until a team needs a change. Change the schema, an example, the tests and the README together, and tell the other teams.

**Skills to use:** none needed.
