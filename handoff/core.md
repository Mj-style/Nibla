# Core handoff

**Written:** 2026-12-27 by the core thread, and 2026-12-28 by the thread that added files.

**Works:** the Rust crate in [core/](../core/src/lib.rs) saves and opens pages, and saves changes by itself. The design is in [decision 5](../docs/adr/0005-a-library-is-one-database.md). Tests kill a program while it writes, fill up the device, damage a page, and make 3,000 random edits. Three reviewers checked saving and folders, two more checked files, and what they found is fixed or listed below.

| Part | Job |
| --- | --- |
| `library.rs` | What the app uses. `change` returns at once, and a thread saves it |
| `shelf.rs` | Folders, notebooks and their pages |
| `store.rs` | The SQLite database |
| `rebuild.rs` | Makes damaged indexes of the database anew, when the library opens |
| `files.rs` | PDFs and images |
| `order.rs` | Keeps strokes and pages in order |
| `page.rs` | A page in memory, kept as the JSON it came with |
| `ink.rs` | Turns pen points into the shared stroke format and back |

**Folders and notebooks (version 5)**

- The database calls a folder or notebook a "shelf", so one table and one set of rules covers both.
- Every page is in one notebook. Quick notes, whiteboards and opened PDFs are notebooks too.
- Deleting only hides things, and `restore` brings them back. Nothing removes them for good yet. Version 24 (trash) must add that, and give the space back to the device.
- Names don't have to be unique. The app should go by id.
- `contents` sorts by name in a plain way: "Week 10" comes before "Week 2", and only A to Z ignore case. The app should sort again for the writer's language.
- Undoing a move is up to the app for now, with one call for each place things came from. That can stop halfway, and a deleted page nearby may end up a place off. When the iPad's undo is designed, let the core hand back what an undo needs.
- Importing a page that is in the library but deleted gives `PageExists`. The app should offer to restore it.

**PDFs and images (version 8)**

- `add_file` copies a PDF, PNG or JPEG in and gives back its fingerprint. `file` says where it is, so the iPad can draw it.
- To open a PDF, make one page per sheet with `Page::blank(size, fingerprint.paper(number))`, then one notebook with all of them. The writer's own PDF as a template works the same way. Page numbers start at 1, but Apple's PDFKit starts at 0.
- The core doesn't look inside a PDF. The app must read its page count and sizes, following "PDF pages" in the [formats](../formats/README.md), and handle a broken or locked one.
- Other image kinds are refused, because Chrome can't draw them all. The app must turn an iPhone's HEIC photos into JPEG first. It must also save a photo the right way up, without a rotation tag (EXIF), because the format doesn't say whether to obey one.
- `file` doesn't say which kind a file is. Its first bytes do: see `is_supported`.
- A page whose file is missing still opens, and `file` says `NoSuchFile`. The app should show the ink on empty paper and say so.
- Files are never removed yet, even if no page uses them. Version 24 (trash) must do that. It has to look at deleted pages too, and leave alone a file that was just added and has no page yet.
- Measured on a cloud Linux machine, not an iPad (2026-12-28): the 500-page, 32 MB test PDF is stored in 73 ms, and its 500 pages are added in 9 ms.

**What the iPad app must do**

- Send each stroke when the pen lifts. If a stroke takes longer than a second, send what there is, then `Replace` it every second. Otherwise a long stroke could be lost.
- Send that `Replace` alone, in its own `change`. Only then can it take the place of an older one that is still waiting, and only if that is the newest change waiting for the page. Everything else waits one by one, so on a full device it uses more and more memory.
- When ink moves from one stroke to another, put both in one `change`, so they're saved together.
- A new page where two entries share an id is refused, unless they are a typed line and the item that draws it. A page stored that way earlier still opens.
- Call `save` when the app goes to the background, inside an iOS background task so that iOS doesn't pause it halfway.
- Never save the path that `file` gives. iOS can move the app's folder between launches, so ask again each time.
- Before the app goes to the App Store, name disk space in its privacy manifest (reason E174.1 in Apple's list). The core asks how much room is left before a repair.
- Call everything except `change` off the main thread. Only `change` never waits for the disk.
- Check `has_unsaved_changes` on every page that `page` gives back. If it's true, don't keep a picture of that page, because its `changed` time isn't final. Read the page again once `save` works. Don't warn the writer because of it: it can be true for a moment on a healthy device, when a stroke arrives while the page is being read. Warn from `trouble`.
- Expect `page` to leave out a change that will be rejected, with everything sent in the same call. All of it comes back through `take_rejected` once the device can save.
- Show `trouble` to the writer. It means changes are only in memory, for example because the iPad is full.
- Check `take_rejected`. It may hold ink. With `Error::Damaged` the stored page is damaged: keep that ink in the app's own files and show it. Anything else is a bug in the app.
- Check `Page::damage` on every page that `page` gives back. If it says something, the page can only be read until the library opens again: every change to it comes back through `take_rejected`, and `new_notebook` and `add_pages` refuse a copy of it. Tell the writer what is missing, from `Page::damaged` (entries) and `Page::damaged_head` (its paper and other fields).
- After erasing or moving strokes, update the lines and hints that used them. The core doesn't check that.
- To change a saved stroke, use `Stroke::from_entry`, then `Stroke::update`. For a single field such as its color, use `Entry::with`. Both keep what a newer Nibla added.
- Add or remove a typed line and the item that draws it in the same `change`.
- Expect a wrong `size` or `paper` to be refused, in `Page::blank` and in `Set`. A whiteboard can't have a file or a margin line, so to turn one into a PDF page, set both in one `change`. The same goes for an old whiteboard that already has a PDF as its paper: a new PDF is refused unless the same `change` sets a size. When paper goes back to blank, take out `patternColor` and `spacing`. A page that already holds a wrong one still opens.

**Broken or unsure**

- Swift can call the core only on pull request 7's branch, not on `main` yet.
- All speeds were measured on made-up ink on a cloud machine. Measure again on the iPad, where making sure data is on the disk takes longer.
- Losing power can't be tested here. We rely on SQLite's own promise for that. PDFs and images rely on being fully on the disk before they get their real name.
- A library can't be opened, even to read, while the device has almost no room at all (under about 32 KB). Nothing is lost, and it opens once there is room.
- Only damage to SQLite's own indexes is repaired. A page that meets it leaves a note, `library.damage`, and the next `Library::open` copies every row into a new library. That opening is slow (12 to 13 seconds for 518 MB and 700,000 strokes on a laptop) and nothing tells the app, so open the library off the main thread. The old file stays as `library.damaged-1.sqlite` and takes as much room again, and nothing deletes it yet. The repair is refused if no index can confirm that the rows are all there, waits if the device lacks room, and is given up for those pages after the app is killed during it three times.
- Nothing can repair any other damaged page yet. It opens with every entry that can be read, and edits to it are never saved. Its own row can still change when it is moved, deleted or restored, or when pages are added or moved in its notebook.
- Some damage can still cost ink on other pages. Pages share blocks of the file, so writing to a healthy page can lose entries of another one, or stop it from opening. Only the page that was written is checked before a save counts. Damage that comes after a page was read may also go unseen. The top of `core/src/store.rs` lists all the limits.
- The first save to a page that wasn't opened reads all of it (about 120 ms for 5,000 strokes on a laptop). Every save also looks up each entry of its page, which adds about 1 ms for each 1,000 strokes. Measure it on the iPad.
- If the disk damages a page's date, that page opens, but its notebook can't list its pages, and the folder that holds the notebook can't list what is in it (`core/src/shelf.rs`).
- After a rename with the clock set back, a new stroke may not raise the notebook's `changed`. The page's own time does go up.
- Opening a page with 10,000 waiting edits took a reviewer 1.3 to 3.4 seconds.
- Which tabs were open isn't stored. Version 8 needs that too, so all PDFs come back after closing the app. The app's own settings are enough, because tabs belong to one device.
- A stored file is only checked when it is added. If the disk damages one later, the core won't notice, but adding it again repairs it.

**Next:** `add_file` still needs a small wrapper for Swift that takes a path or bytes, because Swift can't pass a Rust reader.

**Skills to use:** `tdd`, `diagnosing-bugs`
