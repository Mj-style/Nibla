# A library is one database, with a row for each stroke

A library is a folder holding one SQLite database, `library.sqlite`, and a `files` folder for PDFs and images. Each stroke, line of math and hint is its own row, holding the same JSON as the [shared format](../../formats/README.md), compressed. Reading a page joins its rows back together.

We chose this because autosave has to be small and safe. Saving a stroke writes that stroke and the page's date, however full the page is. SQLite either finishes a save or undoes it, even if the app is killed halfway, so we don't have to write that part ourselves.

Measured on made-up ink on a cloud Linux machine, not an iPad (2026-12-27, `cargo run --release --example measure -- 100000`):

| In a library of 100,000 light pages | Time |
| --- | --- |
| The pen waits for a stroke to be handed over | 0.01 ms, 0.06 ms at worst |
| The stroke is on the disk | 0.4 ms, 2.7 ms at worst |
| The library opens | 0.9 ms |
| A full page of 500 strokes opens | 19 ms |
| The home page lists 200 notebooks | 4 ms, 33 ms at worst |

A full page takes 370 KB on the disk, or 754 KB as plain JSON. Compressing whole pages would be smaller: a separate estimate on similar ink gave 165 KB, against 262 KB for strokes compressed one by one. We gave that up for safe, small saves.

## Considered Options

- **A JSON file for each page**: easy to look at, but every stroke would rewrite the whole page, and 100,000 loose files are slow to list and copy.
- **A page file plus a log of recent strokes**: small saves too, but we would have to write and test our own crash recovery.
- **One database for each notebook**: easier to share one notebook, but search and moving pages would have to work across many files.

## Consequences

- Nobody needs Nibla to read their notes only once they are exported, because the database itself is compressed. Backup (version 15) should write the shared JSON and the `files` folder, because a page holds only its file's fingerprint.
- Each entry carries a checksum, so damaged ink is reported and never opens as different ink.
- A page that is known to be damaged opens with what can be read, and is never written to. Its edits are handed back to the app. We tried twice to write around the damage, and each time a review found ways to lose good ink: SQLite trusts its own blocks, so one wrong number can make it write over other strokes. Pages share blocks, so this lowers the risk for the pages beside it but doesn't remove it. Repairing means copying what can be read into a new file, which is a later task.
- PDFs and images are separate files in a `files` folder beside the database, named by fingerprint. A 32 MB PDF in the database would make every backup and tidy-up of it slower, and the iPad draws a PDF from a file on disk.
- A file is copied under a temporary name, then renamed once all of it is on the disk. So a crash can leave a stray copy, but never half a file under its real name.
- 100,000 completely full pages would need about 37 GB. If real libraries get too big, pages that haven't been touched for a while can be compressed whole.
- Sync (version 43) will need more. Removed strokes leave no trace, and the numbers that hold the drawing order can change.
- Never copy `library.sqlite` alone while Nibla is open. The newest strokes are in `library.sqlite-wal` beside it, and PDFs and images are in `files`.
