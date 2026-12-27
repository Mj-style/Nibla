# Core handoff

**Written:** 2026-12-27, by the core thread.

**Works:** the Rust crate in [core/](../core/src/lib.rs) saves and opens pages, and saves changes by itself. The design is in [decision 5](../docs/adr/0005-a-library-is-one-database.md). Tests kill a program while it writes, fill up the device, and make 3,000 random edits.

| Part | Job |
| --- | --- |
| `library.rs` | What the app uses. `change` returns at once, and a thread saves it |
| `store.rs` | The SQLite database |
| `page.rs` | A page in memory, kept as the JSON it came with |
| `ink.rs` | Turns pen points into the shared stroke format and back |

**What the iPad app must do**

- Send each stroke when the pen lifts. If a stroke takes longer than a second, send what there is, then `Replace` it every second. Otherwise a long stroke could be lost.
- Call `save` when the app goes to the background.
- Show `trouble` to the writer. It means changes are only in memory, for example because the iPad is full.
- Check `take_rejected`. Anything in it is a bug in the app, and may hold ink.
- After erasing or moving strokes, update the lines and hints that used them. The core doesn't check that.
- Use `Entry::with` to change a saved stroke, so fields from a newer Nibla are kept.

**Broken or unsure**

- Swift can't call the core yet. UniFFI is the usual way, but its license is MPL-2.0, so record that first.
- All speeds were measured on made-up ink on a cloud machine. Measure again on the iPad, where making sure data is on the disk takes longer.
- Losing power can't be tested here. We rely on SQLite's own promise for that.
- PDF and image files aren't stored yet, and pages can't be deleted yet.

**Next:** notebooks and folders (version 5).

**Skills to use:** `tdd`, `diagnosing-bugs`
