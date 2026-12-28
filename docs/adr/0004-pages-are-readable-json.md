# Pages are readable JSON with our own ink

A saved page is JSON, and strokes are our own lists of points instead of Apple's PencilKit data. Chrome has to open the same notes, the handwriting reader needs the raw pen movement, and nobody should need Nibla to get their notes back. The full format is in [formats/](../../formats/README.md).

Points are stored as differences, because they compress better. On a made-up page of 500 strokes and 39,725 points (2026-12-27, [script](../../formats/measure-ink.py)):

| How points are stored | Size | Compressed |
| --- | --- | --- |
| **JSON, differences** | 631 KB | 146 KB |
| JSON, plain values | 1,018 KB | 295 KB |
| Binary decimals | 953 KB | 792 KB |

Python read the whole page back in about 15 ms. Real handwriting will give different numbers, so the core team should measure again with real pages.

## Considered Options

- **PencilKit data**: no work on the iPad, but only Apple devices can read it.
- **A binary format**: could be smaller still, but every language would need its own reader, and mistakes would be hard to see.

## Consequences

A dense page is large before compression, so saved files should be compressed, and autosave shouldn't rewrite the whole page for each stroke. Sync (version 43) will need more fields to merge edits. Permanent ids are the part that couldn't be added later, so they are there from the start.
