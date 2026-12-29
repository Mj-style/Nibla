# One database upgrade for backup, trash, search and sync

**Proposed. Not built, and not yet approved by MananJ.**

Backup, trash, tags and sync each need something new in the database of [decision 5](0005-a-library-is-one-database.md). We change it once, before anyone but us has a library, instead of four times. Search gets its own file and needs nothing here.

The hard part is sync: two devices edit the same page without a connection, and later both must show the same page with no ink lost. The rules for that decide what each row has to remember.

## How two copies are merged

1. **Every edit gets a number.** It is one higher than any number the device has made or received. We never compare clocks, because one can be a year off.
2. **Everything is merged one thing at a time.** A stroke, line or hint is one thing. So is each setting of a page, folder or tag, such as its name. The higher number wins, and if two are equal, the higher device id wins. So every device picks the same winner, in whatever order it hears of the changes.
3. **Erasing leaves a record.** The row stays, without its ink. An old copy of the stroke on another device then loses to it, and can't bring the stroke back.
4. **We keep those records for good.** A device that was away for months is then an ordinary merge. Throwing them away saves little, and would need special rules for such devices. That is where ink gets lost.
5. **Emptying the trash erases every entry this device knows of.** If another device had drawn something new on that page, that ink survives, and the page shows up in the trash again.
6. **The writer beats Nibla.** Each entry also remembers the number of the last edit made by the writer (`hand`), and that is compared first. When Nibla reads a line again, `hand` stays the same. So a new reading never replaces a correction, which gets a higher `hand`.

If two people change the same stroke at once, one change wins and the other is gone. The stroke itself is not. If one device erases a stroke while another recolors it, the higher number decides between them.

### Cases that need care

| Case | Rule |
| --- | --- |
| Folder A was moved into B on one device, and B into A on the other | When reading, the one moved last counts as being at the top. Nothing is written, so all devices agree |
| A page's notebook, or a folder's parent, was removed for good | Show the page in the trash, and the folder at the top |
| `size` and `paper` must fit together | They share one stamp, so they always come from the same device |
| A typed line and the item that draws it are two rows | An edit to one also stamps the other, so both win or both lose |
| Both devices split the same stroke with the eraser | Both sets of pieces stay. The writer may see double ink, but none is lost |
| A line uses strokes that lost | The merge lists the pages it changed. The app then checks their lines and hints, as it already must after erasing |
| A page made by a newer Nibla | It isn't merged until this device is updated |

## Order

Strokes and pages keep their order with a key, compared byte by byte. It is a number in 5 bytes, and only something put in between two neighbors gets more bytes.

- Adding at the end counts up by one. If the last row came from another device, it jumps ahead by a random amount of up to 2²⁰. So if two devices each add ten pages, their runs don't mix, except by rare chance.
- Two rows can still get the same key. Then the id decides. Nothing fits between two such strokes, so a new one goes after them. When a page is put there, the pages after it get new keys instead.
- Keys are never renumbered. Today's `place` numbers are, when a gap fills up, and two devices would do that differently.

## The tables

```sql
-- Every device that ever changed this library. `seen` is the highest number we have from it.
CREATE TABLE device (
    num INTEGER PRIMARY KEY,
    id BLOB NOT NULL UNIQUE,
    seen INTEGER NOT NULL
) STRICT;

-- One row. `me` is this device, and `sent` its highest number that sync has delivered.
CREATE TABLE library (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    me INTEGER NOT NULL REFERENCES device (num),
    sent INTEGER NOT NULL
) STRICT;

CREATE TABLE shelf (
    num INTEGER PRIMARY KEY,
    id BLOB NOT NULL UNIQUE,
    kind INTEGER NOT NULL,
    name TEXT NOT NULL,
    color TEXT,
    parent INTEGER REFERENCES shelf (num),
    created INTEGER NOT NULL,
    changed INTEGER NOT NULL,
    deleted INTEGER,
    emptied INTEGER,
    starred INTEGER,
    change INTEGER NOT NULL,
    device INTEGER NOT NULL REFERENCES device (num),
    touched INTEGER NOT NULL
) STRICT;
CREATE INDEX shelf_parent ON shelf (parent);
CREATE INDEX shelf_touched ON shelf (touched);

CREATE TABLE page (
    num INTEGER PRIMARY KEY,
    id BLOB NOT NULL UNIQUE,
    notebook INTEGER NOT NULL REFERENCES shelf (num),
    place BLOB NOT NULL,
    version INTEGER NOT NULL,
    changed INTEGER NOT NULL,
    deleted INTEGER,
    emptied INTEGER,
    starred INTEGER,
    change INTEGER NOT NULL,
    device INTEGER NOT NULL REFERENCES device (num),
    touched INTEGER NOT NULL,
    head TEXT NOT NULL
) STRICT;
CREATE INDEX page_order ON page (notebook, place);
CREATE INDEX page_changed ON page (notebook, deleted, changed);
CREATE INDEX page_touched ON page (touched);

-- An erased entry has an empty body. `hand` is null when it equals `change`, which costs nothing.
CREATE TABLE entry (
    page INTEGER NOT NULL REFERENCES page (num),
    list INTEGER NOT NULL,
    id BLOB NOT NULL,
    place BLOB NOT NULL,
    change INTEGER NOT NULL,
    hand INTEGER,
    device INTEGER NOT NULL REFERENCES device (num),
    body BLOB NOT NULL,
    UNIQUE (page, list, id)
) STRICT;
CREATE INDEX entry_order ON entry (page, list, place);

CREATE TABLE tag (
    num INTEGER PRIMARY KEY,
    id BLOB NOT NULL UNIQUE,
    name TEXT NOT NULL,
    color TEXT,
    deleted INTEGER,
    change INTEGER NOT NULL,
    device INTEGER NOT NULL REFERENCES device (num),
    touched INTEGER NOT NULL
) STRICT;

-- `tagged` is 0 once the tag is taken off again.
CREATE TABLE page_tag (
    page INTEGER NOT NULL REFERENCES page (num),
    tag INTEGER NOT NULL REFERENCES tag (num),
    tagged INTEGER NOT NULL,
    change INTEGER NOT NULL,
    device INTEGER NOT NULL REFERENCES device (num),
    PRIMARY KEY (tag, page)
) STRICT, WITHOUT ROWID;
CREATE INDEX page_tag_page ON page_tag (page);

-- Who last changed one setting of a shelf (kind 0), page (1) or tag (2). A setting without
-- a row here was never changed, so the stamp of the shelf, page or tag itself counts.
CREATE TABLE stamp (
    kind INTEGER NOT NULL,
    num INTEGER NOT NULL,
    field TEXT NOT NULL,
    change INTEGER NOT NULL,
    device INTEGER NOT NULL REFERENCES device (num),
    PRIMARY KEY (kind, num, field)
) STRICT, WITHOUT ROWID;
```

- **`touched`** is the number of the last edit or merge that reached this row, or an entry or tag on this page. Backup, search and sync use it to find what is new without reading everything. The next number is one more than the highest `touched`, so no counter has to be saved with each stroke.
- **Settled readings** stay inside the line, as the [shared format](../../formats/README.md#the-reading) has them. `hand` protects them.
- **Search** goes in `search.sqlite` beside the library, using SQLite's own full-text search (FTS5), which our build already includes. It can always be made again from the library, so it isn't backed up, and if it gets damaged we delete it.

## What it costs

Measured in SQLite on a laptop with made-up ink, 2026-12-29:

| | Today | New |
| --- | --- | --- |
| A page of 500 strokes, 670 bytes of ink each | 437 KB | 437 KB |
| A page of 20 strokes | 17.9 KB | 18.1 KB |
| The same 500 strokes, all erased | 0 | 44 KB, or 87 bytes a stroke |
| Written to disk when one stroke is saved | 24 KB | 29 KB |
| Saving one stroke, middle of 300 | 0.64 ms | 0.69 ms |
| Reading a page of 500 strokes, middle of 200 | 1.95 ms | 1.94 ms |

The stamps cost nothing overall, because the shorter order keys and one smaller index make up for them. What does cost space is erased ink: a million erased strokes take about 87 MB, for good. An iPad will be slower than this laptop, so measure again there.

## Upgrading

- **The tables are rebuilt, not extended.** `UNIQUE (page, list, place)` has to go, because two devices may pick the same place, and SQLite can only drop such a rule by rebuilding. An old Nibla refuses a newer library anyway ("made by a newer version", `NewerLibrary`), so keeping the old columns would help nobody. It changes nothing in the file.
- It happens in one transaction, so a crash or a full iPad leaves the old library as it was. For a moment it needs free space of about twice the library's size: a 175 MB library grew to 521 MB, and then went back to 174 MB. Copying its 200,000 strokes took 11 seconds. So the app must check for space first, and show that it is working. PDFs and images are separate files and aren't copied.
- Rows are copied in order, and get the keys and stamps of a single first edit.
- **Entries without an id** can come from imported pages. They get one from the SHA-256 of their page, list, place and body, only in the `id` column. Nothing can edit such an entry, so its id never has to change.
- **Damaged entries** are copied as they are, never dropped.

## Devices and backups

- A device makes its own random id. A copied library would have two devices with one id, handing out the same numbers for different ink. So the app also keeps the id outside the library, where a copy doesn't take it along. If the two differ, the library gets a new device.
- Putting back a backup always makes a new device. If iOS itself puts back an old copy, sync notices that others have seen higher numbers from this device than it has. Then it becomes a new device too, and stamps everything above `sent` again.
- A backup holds the stamps and erasure records. So restoring into a library that isn't empty is the same merge as sync, and needs no rules of its own.

## How it was tested

A small program outside the core plays 2 to 4 devices that draw, change, erase, move folders, empty the trash and sync at random, with clocks up to a year off. A separate referee keeps track of who knew what. In 5,000 runs every stroke that nobody erased was still there, no erased stroke came back, and all devices ended up equal in whatever order they merged. Switching off any one of six rules made it fail.

It tests the rules, not the Rust code. Card Y02 has to run the same checks on the real merge.

## Considered options

- **Only adding columns**: a smaller upgrade, but it keeps the rule that breaks when two devices add at the same place.
- **Throwing erasure records away after some months**: saves little, and needs the special rules described above.
- **A log of every edit**: gives a full history, but stores each stroke twice and never stops growing.
- **Merging whole pages, or using clocks**: simple, and loses ink.
- **One stamp for a whole page or folder**: a rename on one device would undo a move on the other.

## For MananJ to decide

1. When the trash is emptied on one device and there is new ink from another, that page comes back in the trash with only the new ink. Is that right? We suggest yes, because the other choice loses ink.
2. Nibla remembers forever that something was erased, but not what it was. Is that fine? We suggest yes.
