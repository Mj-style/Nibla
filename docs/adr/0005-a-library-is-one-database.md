# A library is one database, with a row for each stroke

A library is a folder holding one SQLite database, `library.sqlite`. Each stroke, line of math and hint is its own row, holding the same JSON as the [shared format](../../formats/README.md), compressed. Reading a page joins its rows back together.

We chose this because autosave has to be small and safe. Saving a stroke writes one row, however full the page is. SQLite either finishes a save or undoes it, even if the app is killed halfway, so we don't have to write that part ourselves.

Measured on made-up ink on a cloud Linux machine, not an iPad (2026-12-27, `cargo run --release --example measure -- 100000`):

| In a library of 100,000 light pages | Time |
| --- | --- |
| The pen waits for a stroke to be handed over | 0.01 ms, 0.06 ms at worst |
| The stroke is on the disk | 0.3 ms, 1.3 ms at worst |
| The library opens | 0.3 ms |
| A full page of 500 strokes opens | 18 ms |

A full page takes 370 KB on the disk, or 754 KB as plain JSON. Compressing whole pages would be smaller: a separate estimate on similar ink gave 165 KB, against 262 KB for strokes compressed one by one. We gave that up for safe, small saves.

## Considered Options

- **A JSON file for each page**: easy to look at, but every stroke would rewrite the whole page, and 100,000 loose files are slow to list and copy.
- **A page file plus a log of recent strokes**: small saves too, but we would have to write and test our own crash recovery.
- **One database for each notebook**: easier to share one notebook, but search and moving pages would have to work across many files.

## Consequences

- Nobody needs Nibla to read their notes only once they are exported, because the database itself is compressed. Backup (version 15) should write the shared JSON.
- PDFs and images will be separate files in the same folder, named by fingerprint. They aren't built yet.
- 100,000 completely full pages would need about 37 GB. If real libraries get too big, pages that haven't been touched for a while can be compressed whole.
- Never copy `library.sqlite` alone while Nibla is open. The newest strokes are in `library.sqlite-wal` beside it.
