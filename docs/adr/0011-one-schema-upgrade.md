# One database upgrade for backup, trash, search and sync

**Proposed. Not built, and not yet approved by MananJ.**

Backup, trash, tags and sync each need something new in the database of [decision 5](0005-a-library-is-one-database.md). We change it once, before anyone but us has a library, instead of four times.

The hard part is sync: two devices edit the same page without a connection, and later both must show the same page with no ink lost. The rules for that decide what each row has to remember.

## How two copies are merged

1. **Every edit gets a number**, one higher than any number this device has made or received. We never compare clocks, because one can be a year off.
2. **Everything is merged one thing at a time.** An entry is one thing, and so is a tag, and each setting of a page, folder or notebook. Each carries a **stamp**: the number and device of its last edit, and for an entry also `hand` (rule 3). The higher number wins. If two are equal, the higher device id wins, so every device picks the same one.
3. **The writer beats Nibla.** `hand` is the number of the last edit the writer made, and it is compared first. Drawing, moving and correcting count as the writer. Reading, grouping and checking count as Nibla: they leave `hand` alone, and a line or hint that Nibla makes starts at 0.
4. **Erasing leaves a trace.** The row stays, without its ink. It keeps the stamp of the version that was erased, and `erased` and `eraser` say which edit did it. So it beats old copies of that version, but a change made elsewhere without knowing about the erasing beats it.
5. **Undoing an erase is a new edit** of the same row, with a new number and `hand`. Reading, ordering and "is this id taken?" skip erased rows.
6. **We keep the traces for good.** A device that was away for months is then an ordinary merge. A million strokes of ink take about 870 MB, and their traces 93 MB.

In short, two versions are compared by `hand`, then erased before not erased, then number, then device id. A setting has no `hand`; its number is used instead. Compare `device.id`, never `device.num`, because each library numbers devices its own way.

If two people change the same stroke at once, one change wins and the other is gone. The stroke itself is not.

### The trash

- **Emptying it erases** all that this device knows of in the trash: entries, names, colors and bookmark notes. A page keeps its size and paper. `emptied` is set, also by rule 4: it keeps the stamp of `deleted`, so taking the page out elsewhere beats it.
- **An emptied page with an item on it is shown in the trash.** That happens if another device had added or changed ink there. Lines and hints alone don't count.
- **Taking something out of the trash**, also by moving it, counts as a new edit of everything in it, and clears `emptied`. So it survives if another device empties the trash at that moment. The cost is saving and sending all of it again: 437 KB for a full page.
- If a page's notebook is gone, the page is in the trash. Taking it out brings the notebook back, or moves the page to another one. If a folder's parent is gone, the folder is at the top.
- **One gap:** you move a page to another notebook on one iPad, and before it syncs, delete the old notebook and empty the trash on another. The page is then erased. So Nibla should warn before emptying if a device hasn't synced since.
- A PDF can go once no page outside or in the trash uses it. If such a page comes back, the device that brought it back still has the file.

### Cases that need care

| Case | Rule |
| --- | --- |
| Two devices read the same ink, so two lines share a stroke | After a merge, Nibla keeps the line with the higher `hand`, then the higher id, and erases the other. A line the writer corrected therefore wins |
| A line no longer fits its strokes, because parts of it lost | The app checks the lines and hints of merged pages, as it already must after erasing |
| A typed line and the item that draws it are two rows | Any edit to one, also Nibla's, stamps both alike |
| The eraser cuts a stroke in two on one device | The pieces are new strokes. If the other device changed or cut it too, both sets stay. The writer may see double ink |
| `size` and `paper`, `notebook` and `place`, `deleted` and `emptied` | Each pair is one setting, so it always comes from one device |
| Folder A was moved into B on one device, and B into A on the other | When reading, the one moved last counts as being at the top. The next move of a folder also saves where the others are shown, so none jumps |
| `changed` and `version` | They have no stamp: the larger one wins. `changed` is only for show, and may differ between devices until the next edit |
| A damaged entry | It is never sent. A sound copy with the same stamp replaces it |

## How devices sync

Devices sync through one shared copy: iCloud or our server (a later decision). It is merged by the same rules.

- **`seen`** says, for each device, up to which number we have everything. The other side sends only what is newer.
- Folders, notebooks and tags come first, then each page with everything on it, in one transaction each (all of it is saved, or none).
- **`seen` is raised only at the very end**, in the last transaction, and to what the sender had seen when it began. If the connection drops, nothing is missed: the rest is sent again.
- **A page made by a newer Nibla is skipped**, and then no `seen` is raised. Everything comes again until this device is updated. Both sides must know this version of the tables.
- **A merge takes a number too**, higher than any in either copy. `touched` is set to it on every page, folder and tag that changed, and `seen` for the device itself. The next number is one more than the highest `touched` or `seen`, so none is ever used twice.

### When a copy of a library appears

A copied library would hand out the same numbers as the original, for different ink. So the copy must become a **new device**.

- **A new iPad set up from another's backup.** The device id is also kept outside the library, where it doesn't move to another iPad (a Keychain item for this device only; to be tried on real iPads). If it is missing or different, this is a new device.
- **iOS puts an old copy back on the same iPad.** `sent` is the highest number this device has ever tried to send, saved just before sending. The shared copy keeps the highest number it ever received from each device, also from a sync that broke off. If that is above `sent`, this is an old copy.
- **Becoming a new device:** edits above `sent` get the new device id but keep their numbers, and `seen` for the old id is set to `sent`. A new number would beat an erasure made since.

### Restoring a backup

A backup is the shared JSON and the files, without stamps or traces. Restoring adds what is missing or erased, as new edits, and leaves everything that is here as it is. So it is the same for an empty library and a full one. A library that syncs must sync first, to know what is missing.

## Order

Strokes and pages keep their order with a key, compared byte by byte, then by id. It is a number in 5 bytes, starting at 2³⁹. Only something put in between two neighbors gets more bytes: 130 after 1,000 in one spot.

- Adding at the end counts up by one, and at the start down by one. If this device didn't add the neighbor itself since the app was opened, it jumps by a random amount of up to 2²⁰. So if two devices each add ten pages, their runs don't mix, except by rare chance.
- Two rows can get the same key. Nothing fits between two such strokes, so a new one goes after them. When a page is put there, the pages after it get new keys.

## The tables

```sql
-- Every device that ever changed this library. `seen`: we have everything it did up to this number.
CREATE TABLE device (
    num INTEGER PRIMARY KEY, id BLOB NOT NULL UNIQUE,
    seen INTEGER NOT NULL
) STRICT;

-- One row. `me` is this device, and `sent` the highest number it has tried to send.
CREATE TABLE library (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    me INTEGER NOT NULL REFERENCES device (num),
    sent INTEGER NOT NULL
) STRICT;

-- A folder or a notebook. `deleted` is when it went to the trash. `emptied` and `starred` are 1 or null.
-- `change` and `device` are the stamp of its settings, except those with a row in `stamp`.
CREATE TABLE shelf (
    num INTEGER PRIMARY KEY, id BLOB NOT NULL UNIQUE,
    kind INTEGER NOT NULL,
    name TEXT NOT NULL, color TEXT,
    parent INTEGER REFERENCES shelf (num),
    created INTEGER NOT NULL, changed INTEGER NOT NULL,
    deleted INTEGER, emptied INTEGER, starred INTEGER,
    change INTEGER NOT NULL, device INTEGER NOT NULL REFERENCES device (num),
    touched INTEGER NOT NULL
) STRICT;
CREATE INDEX shelf_parent ON shelf (parent);
CREATE INDEX shelf_touched ON shelf (touched);

CREATE TABLE page (
    num INTEGER PRIMARY KEY, id BLOB NOT NULL UNIQUE,
    notebook INTEGER NOT NULL REFERENCES shelf (num),
    place BLOB NOT NULL,
    version INTEGER NOT NULL, changed INTEGER NOT NULL,
    deleted INTEGER, emptied INTEGER, starred INTEGER,
    change INTEGER NOT NULL, device INTEGER NOT NULL REFERENCES device (num),
    touched INTEGER NOT NULL,
    head TEXT NOT NULL
) STRICT;
CREATE INDEX page_order ON page (notebook, place);
CREATE INDEX page_changed ON page (notebook, deleted, changed);
CREATE INDEX page_touched ON page (touched);

-- `hand` is null when it equals `change`, which saves space. An erased entry has an empty body.
CREATE TABLE entry (
    page INTEGER NOT NULL REFERENCES page (num), list INTEGER NOT NULL, id BLOB NOT NULL,
    place BLOB NOT NULL,
    change INTEGER NOT NULL,
    hand INTEGER,
    device INTEGER NOT NULL REFERENCES device (num),
    erased INTEGER, eraser INTEGER REFERENCES device (num),
    body BLOB NOT NULL,
    UNIQUE (page, id, list)
) STRICT;
CREATE INDEX entry_order ON entry (page, list, place);

CREATE TABLE tag (
    num INTEGER PRIMARY KEY, id BLOB NOT NULL UNIQUE,
    name TEXT NOT NULL, color TEXT,
    change INTEGER NOT NULL, device INTEGER NOT NULL REFERENCES device (num),
    erased INTEGER, eraser INTEGER REFERENCES device (num),
    touched INTEGER NOT NULL
) STRICT;

-- A tag on a folder or notebook (kind 0) or a page (1). `tagged` is 0 once it is taken off.
CREATE TABLE tag_link (
    tag INTEGER NOT NULL REFERENCES tag (num),
    kind INTEGER NOT NULL, num INTEGER NOT NULL,
    tagged INTEGER NOT NULL,
    change INTEGER NOT NULL, device INTEGER NOT NULL REFERENCES device (num),
    PRIMARY KEY (tag, kind, num)
) STRICT, WITHOUT ROWID;
CREATE INDEX tag_link_num ON tag_link (kind, num);

-- The stamp of one setting that was changed or erased later. The settings of a shelf (kind 0) are
-- name, color, parent, trash and starred. Those of a page (1) are where (notebook and place),
-- trash (deleted and emptied), look (size and paper), starred, and any other field of its head.
CREATE TABLE stamp (
    kind INTEGER NOT NULL, num INTEGER NOT NULL,
    field TEXT NOT NULL,
    change INTEGER NOT NULL, device INTEGER NOT NULL REFERENCES device (num),
    erased INTEGER, eraser INTEGER REFERENCES device (num),
    PRIMARY KEY (kind, num, field)
) STRICT, WITHOUT ROWID;
```

- **`touched`** never goes down and is never sent. Backup, search and page pictures remember up to which number they are done, and read only what is above it.
- **Search** goes in `search.sqlite` beside the library, using SQLite's full-text search (FTS5), which our build includes. It is made again if it is damaged or belongs to another device id, so it isn't backed up. For PDFs, the app has to read their text again.
- **For card C08:** `change` must be told whether the writer or Nibla made an edit, and `Store::preview` must keep the stored keys.

## Upgrading

`UNIQUE (page, list, place)` has to go, because two devices may pick the same place. SQLite can only do that by rebuilding the table. In one transaction, Rust first gives every entry an id. Then this runs, with the tables above made in the middle:

```sql
ALTER TABLE shelf RENAME TO old_shelf;
ALTER TABLE page RENAME TO old_page;
ALTER TABLE entry RENAME TO old_entry;
DROP INDEX shelf_parent; DROP INDEX page_changed;
-- (the new tables)
INSERT INTO device VALUES (1, randomblob(16), 1);
INSERT INTO library VALUES (1, 1, 0);
INSERT INTO shelf SELECT num, id, kind, name, color, parent, created, changed, deleted, NULL, NULL, 1, 1, 1 FROM old_shelf;
INSERT INTO page SELECT num, id, notebook,
    unhex(printf('%010x', 549755813888 + row_number() OVER (PARTITION BY notebook ORDER BY place))),
    version, changed, deleted, NULL, NULL, 1, 1, 1, head FROM old_page;
INSERT INTO entry SELECT page, list, id,
    unhex(printf('%010x', 549755813888 + row_number() OVER (PARTITION BY page, list ORDER BY place))),
    1, NULL, 1, NULL, NULL, body FROM old_entry ORDER BY page, list, place;
DROP TABLE old_entry; DROP TABLE old_page; DROP TABLE old_shelf;
```

- **If SQLite can't read a row**, the copy fails and is undone. Then we copy row by row into a new file, because writing in a damaged one isn't safe. The ids and order also stand in the old indexes, so an unreadable entry stays as a damaged one, and an unreadable page keeps its ink and gets plain paper. An unreadable folder or notebook is called "Damaged". One rename puts the new file in place, and the old one stays beside it. If the indexes can't be read either, nothing is changed.
- **An entry without an id** can come from an imported page. Its id is the first 16 bytes of the SHA-256 of the page's id, the list (one byte), how many equal entries come before it (four bytes) and its JSON. So importing or restoring it again gives the same id. If it is damaged, the id is random.
- **It can be cut off** by a crash, a full iPad or iOS, and then the old library is still there. It needs free space of about twice the library's size, so the app checks that first. It runs off the main thread, shows that it is working and asks iOS for time.
- Afterwards, `PRAGMA incremental_vacuum` and a checkpoint give the space back.
- An old Nibla refuses the new library and doesn't touch it (`NewerLibrary`).

## What it costs

Measured in SQLite on a laptop, 2026-12-29. The made-up ink is random and can't be compressed, so pages are bigger than in decision 5.

| | Today | New |
| --- | --- | --- |
| A page of 500 strokes, 670 bytes of ink each | 437 KB | 437 KB |
| A page of 20 strokes | 17.9 KB | 18.1 KB |
| The same 500 strokes, all erased | 0 | 46 KB, or 93 bytes a stroke |
| Written to disk when one stroke is saved | 25 KB | 29 KB |
| Saving one stroke, middle of 300 | 0.8 ms | 0.7 ms |
| Reading a page of 500 strokes, middle of 200 | 1.4 ms | 1.3 ms |

The differences in time are smaller than those between two runs. During the upgrade, a 175 MB library with 200,000 strokes grew to 526 MB, and went back to 175 MB. That took 6 seconds, and up to 21 in earlier tries. An iPad will be slower, so measure again there.

## How it was tested

Small programs outside the core. They test the rules and the SQL, not the Rust code, so card Y02 has to run the same checks on the real merge.

**Merging.** 15,000 random runs with 2 to 6 devices, clocks up to a year off, and connections that drop halfway. The devices draw, type, recolor, cut, erase, undo, read, correct, tag, move, use the trash, back up and restore. In half of the runs iOS puts back old copies or sets up a new iPad from one. In the other half devices also merge directly, in several orders.

A separate referee keeps track of who knew what. In every run all devices ended up equal, no stroke was lost that nobody had erased, nothing came back once every version of it had been erased, and each stroke held exactly what someone last put there. In about 1 of 140 checks our rules don't promise which version wins (the exception in question 1 below is an example), and the referee accepts either.

We also switched off or changed 32 rules, one at a time. The random runs noticed 26. The other 6 were noticed only by a test of a single case: damaged entries, the jump in order keys, `hand` starting at 0, which of two lines stays, wiping names, and a later move after a folder loop.

**Upgrading.** The SQL above ran on a small library made with the real version 1 tables. We compared every row, made it fail at the last step, and damaged four places: a long stroke, and the entry, page and shelf tables.

**Not tested:** the shared `size` and `paper` or `notebook` and `place` stamps, new keys for pages after a tie, hints, the check of lines after a merge, a full disk, an app killed while upgrading, and anything on an iPad.

## Considered options

- **Only adding columns**: a smaller upgrade, but it keeps the rule that breaks when two devices add at the same place.
- **Throwing traces away after some months**: saves a tenth, and needs special rules for devices that were away. That is where ink gets lost.
- **A log of every edit**: gives a full history, but stores each stroke twice and never stops growing.
- **Merging whole pages, or using clocks**: simple, and loses ink.
- **One stamp for a whole page or folder**: a rename on one device would undo a move on the other.

## For MananJ to decide

Other answers would change the rules, but not the tables.

1. **You erase a stroke on one device and recolor it on another. Does it stay?** We suggest yes: erasing again is easy, drawing again isn't. If you cut it in two, the whole stroke then comes back on top of the pieces. One exception: if the device that erased it had also changed it, unknown to the other, the higher number can decide, and the stroke may go.
2. **You restore a backup. Does what you erased since then come back?** We suggest yes, because that is usually why people restore. It also brings back strokes you erased on pages you still use, so the app should let you choose pages.
3. **Does emptying the trash also wipe names and bookmark notes?** We suggest yes. If a page comes back, its notebook then has no name. Nibla still remembers forever that something was erased, and when a page was made, but not what it was.
4. **You empty the trash, and another device had put new ink on one of those pages. Does the page come back in the trash?** We suggest yes, with only the ink that was added or changed there. The other choice loses ink.
