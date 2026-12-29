//! Opening and changing pages after something saved was damaged on the disk.

use std::path::Path;

use nibla_core::{Change, Entry, Error, Library, List, Page, Place, Uuid};
use rusqlite::{Connection, params};

const PAPER: &str = r##"{"kind":"plain","color":"#ffeeddff","pattern":"blank"}"##;

fn entry(id: Uuid, text: &str) -> Entry {
    Entry::parse(&format!(r#"{{"id":"{id}","text":"{text}"}}"#)).unwrap()
}

fn stroke(id: Uuid, width: u64) -> Entry {
    Entry::parse(&format!(
        r##"{{"kind":"stroke","id":"{id}","tool":"pen","color":"#1a1a1aff","width":{width},"dash":"solid","start":1,"points":{{"x":[9000,210,-10],"y":[10,-15,5],"t":[0,4,4]}}}}"##
    ))
    .unwrap()
}

fn add(list: List, entry: Entry, place: Place) -> Change {
    Change::Add { list, entry, place }
}

fn new_ink() -> Change {
    add(List::Items, stroke(Uuid::new_v4(), 5), Place::End)
}

/// A library with one page: three strokes, and two entries in each other list.
struct Setup {
    folder: tempfile::TempDir,
    library: Library,
    page: Page,
}

impl Setup {
    fn new() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank(r#"{"width":61200,"height":79200}"#, PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
        let mut changes = vec![];
        for _ in 0..3 {
            changes.push(add(List::Items, stroke(Uuid::new_v4(), 140), Place::End));
        }
        for list in [List::Lines, List::Hints] {
            changes.push(add(list, entry(Uuid::new_v4(), "one"), Place::End));
            changes.push(add(list, entry(Uuid::new_v4(), "two"), Place::End));
        }
        library.change(page.id(), changes);
        library.save().unwrap();
        let page = library.page(page.id()).unwrap();
        assert!(library.take_rejected().is_empty());
        Setup { folder, library, page }
    }

    fn id(&self, list: List, i: usize) -> Uuid {
        self.page.list(list)[i].id().unwrap()
    }

    fn open(&self) -> Page {
        self.library.page(self.page.id()).unwrap()
    }

    fn db(&self) -> Connection {
        open_db(self.folder.path())
    }

    /// Makes one change, and gives back why it was refused, if it was.
    fn change(&self, changes: Vec<Change>) -> Option<Error> {
        self.library.change(self.page.id(), changes.clone());
        self.library.save().unwrap();
        let mut rejected = self.library.take_rejected();
        let rejected = rejected.pop()?;
        assert_eq!(rejected.changes, changes, "what was refused comes back whole");
        Some(rejected.why)
    }
}

fn open_db(folder: &Path) -> Connection {
    let db = Connection::open(folder.join("library.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    // These tests write a lot, and none of it has to survive losing power.
    db.pragma_update(None, "synchronous", "off").unwrap();
    db
}

fn row_of(db: &Connection, list: List, id: Uuid) -> i64 {
    db.query_row("SELECT rowid FROM entry WHERE list = ?1 AND id = ?2", params![list as i64, id], |row| row.get(0))
        .unwrap()
}

fn body(db: &Connection, row: i64) -> Vec<u8> {
    db.query_row("SELECT body FROM entry WHERE rowid = ?1", [row], |row| row.get(0)).unwrap()
}

fn set_body(db: &Connection, row: i64, body: &[u8]) {
    db.execute("UPDATE entry SET body = ?2 WHERE rowid = ?1", params![row, body]).unwrap();
}

/// Breaks the middle of one row, and gives back the row and its damaged bytes.
fn damage(db: &Connection, list: List, id: Uuid) -> (i64, Vec<u8>) {
    let row = row_of(db, list, id);
    let mut bytes = body(db, row);
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
    set_body(db, row, &bytes);
    (row, bytes)
}

fn head(db: &Connection) -> Vec<u8> {
    db.query_row("SELECT CAST(head AS BLOB) FROM page", [], |row| row.get(0)).unwrap()
}

fn set_head(db: &Connection, head: &[u8]) {
    db.execute("UPDATE page SET head = CAST(?1 AS TEXT)", [head]).unwrap();
}

#[test]
fn one_flipped_byte_in_any_row_leaves_the_rest_open() {
    let setup = Setup::new();
    assert!(setup.page.damaged().is_empty());
    let db = setup.db();
    for list in [List::Items, List::Lines, List::Hints] {
        let id = setup.id(list, 1);
        let row = row_of(&db, list, id);
        let good = body(&db, row);
        let mut reported = 0;
        for i in 0..good.len() {
            for flip in [1 << (i % 8), 0xff] {
                let mut bad = good.clone();
                bad[i] ^= flip;
                set_body(&db, row, &bad);
                let page = setup.open();
                assert_eq!(body(&db, row), bad, "the damaged row is still on the disk");
                if page.damaged().is_empty() {
                    // A few bits in the first bytes don't matter for reading.
                    assert_eq!(page, setup.page, "byte {i} changed the page and nobody noticed");
                    continue;
                }
                reported += 1;
                assert_eq!(page.damaged().len(), 1);
                assert_eq!(page.damaged()[0].list, Some(list));
                assert_eq!(page.damaged()[0].id, Some(id));
                assert!(!page.damaged()[0].why.is_empty());
                assert_eq!(page.damaged_head(), None);
                for other in [List::Items, List::Lines, List::Hints] {
                    let mut expected = setup.page.list(other).to_vec();
                    if other == list {
                        expected.remove(1);
                    }
                    assert_eq!(page.list(other), expected);
                }
            }
        }
        assert!(reported >= good.len() * 2 - 8, "only {reported} of {} flips were reported", good.len() * 2);
        set_body(&db, row, &good);
    }
    assert_eq!(setup.open(), setup.page);
}

#[test]
fn a_damaged_checksum_alone_counts_as_damage() {
    let setup = Setup::new();
    let db = setup.db();
    let row = row_of(&db, List::Items, setup.id(List::Items, 0));
    let good = body(&db, row);
    for i in good.len() - 4..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 1;
        set_body(&db, row, &bad);
        let page = setup.open();
        assert_eq!(page.damaged().len(), 1);
        assert_eq!(page.list(List::Items), &setup.page.list(List::Items)[1..]);
    }
}

#[test]
fn a_page_with_every_row_damaged_opens_and_takes_new_ink() {
    let setup = Setup::new();
    let db = setup.db();
    let mut rows = vec![];
    for list in [List::Items, List::Lines, List::Hints] {
        for entry in setup.page.list(list) {
            rows.push(damage(&db, list, entry.id().unwrap()));
        }
    }
    set_head(&db, b"{broken");
    let page = setup.open();
    assert_eq!(page.damaged().len(), 7);
    assert!(page.damaged_head().is_some());
    assert_eq!(page.list(List::Items), []);

    assert_eq!(setup.change(vec![new_ink()]), None);
    let page = setup.open();
    assert_eq!(page.list(List::Items).len(), 1);
    assert_eq!(page.damaged().len(), 7);
    for (row, bytes) in &rows {
        assert_eq!(&body(&db, *row), bytes);
    }
    assert_eq!(head(&db), b"{broken");
}

#[test]
fn later_saves_never_touch_a_damaged_row() {
    for list in [List::Items, List::Lines, List::Hints] {
        let setup = Setup::new();
        let db = setup.db();
        let (good, id) = (setup.id(list, 0), setup.id(list, 1));
        let (row, bytes) = damage(&db, list, id);

        let replaced = setup.change(vec![Change::Replace { list, entry: stroke(id, 1) }]);
        assert!(matches!(replaced, Some(Error::Damaged(_))), "{replaced:?}");
        let removed = setup.change(vec![Change::Remove { list, id }]);
        assert!(matches!(removed, Some(Error::Damaged(_))), "{removed:?}");
        let added = setup.change(vec![add(list, stroke(id, 1), Place::End)]);
        assert_eq!(added, Some(Error::EntryExists(id)));
        // Removing and adding again in one go must not get round it.
        let both = setup.change(vec![Change::Remove { list, id }, add(list, stroke(id, 1), Place::End)]);
        assert!(matches!(both, Some(Error::Damaged(_))), "{both:?}");

        // Always going between the same two entries uses up the numbers in between, so
        // every row is given a new place.
        let place = |db: &Connection| -> i64 {
            db.query_row("SELECT place FROM entry WHERE rowid = ?1", [row], |row| row.get(0)).unwrap()
        };
        let before = place(&db);
        for _ in 0..40 {
            assert_eq!(setup.change(vec![add(list, entry(Uuid::new_v4(), "new"), Place::After(good))]), None);
        }
        assert_ne!(place(&db), before, "this test must make the rows move");
        assert_eq!(setup.change(vec![Change::Replace { list, entry: stroke(good, 1) }]), None);
        assert_eq!(setup.change(vec![Change::Remove { list, id: good }]), None);
        assert_eq!(setup.change(vec![Change::Set { field: "bookmark".into(), json: Some("true".into()) }]), None);

        // Deleting the page and bringing it back keeps the row too.
        setup.library.delete_pages(&[setup.page.id()]).unwrap();
        setup.library.restore_pages(&[setup.page.id()]).unwrap();
        assert_eq!(body(&db, row), bytes);
        let page = setup.open();
        assert_eq!(page.damaged().len(), 1);
        assert_eq!(page.damaged()[0].id, Some(id));
        assert_eq!(page.list(list).len(), setup.page.list(list).len() - 2 + 40);

        // Once the row is mended, the entry is back.
        let mut mended = bytes.clone();
        mended[bytes.len() / 2] ^= 0x55;
        set_body(&db, row, &mended);
        assert!(setup.open().list(list).contains(&setup.page.list(list)[1]));
        assert!(setup.open().damaged().is_empty());
    }
}

#[test]
fn a_damaged_page_head_still_shows_all_the_ink() {
    let setup = Setup::new();
    let db = setup.db();
    let good = head(&db);
    for i in 0..good.len() {
        for flip in [1 << (i % 8), 0xff] {
            let mut bad = good.clone();
            bad[i] ^= flip;
            set_head(&db, &bad);
            let page = setup.open();
            for list in [List::Items, List::Lines, List::Hints] {
                assert_eq!(page.list(list), setup.page.list(list));
            }
            assert!(page.damaged().is_empty());
            // Whatever happened, the page can be shown and has all its fields.
            Page::parse(&page.to_json()).unwrap();
            if flip == 0xff {
                assert!(page.damaged_head().is_some(), "byte {i}: this is never valid text");
            }
            assert_eq!(head(&db), bad);
        }
    }
}

#[test]
fn a_damaged_page_head_is_never_overwritten() {
    let setup = Setup::new();
    let db = setup.db();
    let good = String::from_utf8(head(&db)).unwrap();
    let id = setup.page.id().to_string();
    let other_id = Uuid::new_v4().to_string();
    for bad in [
        good.replacen('{', "[", 1),
        good.replace("\"paper\"", "\"pbper\""),
        good.replace("\"size\"", "\"sizd\""),
        good.replace("\"created\"", "\"creatde\""),
        good.replace("nibla.page", "nibla.pagf"),
        good.replace("\"version\":1", "\"version\":3"),
        good.replace(&id, &other_id),
        String::new(),
    ] {
        assert_ne!(bad, good);
        set_head(&db, bad.as_bytes());
        assert!(setup.open().damaged_head().is_some(), "{bad}");
        for (field, json) in [("paper", Some(PAPER)), ("size", Some("null")), ("bookmark", None)] {
            let set = Change::Set { field: field.into(), json: json.map(str::to_owned) };
            let why = setup.change(vec![set]);
            assert!(matches!(why, Some(Error::Damaged(_))), "{why:?}");
        }
        let before = setup.open().list(List::Items).len();
        assert_eq!(setup.change(vec![new_ink()]), None, "ink is still saved");
        assert_eq!(setup.open().list(List::Items).len(), before + 1);
        assert_eq!(head(&db), bad.as_bytes());
    }
}

#[test]
fn a_row_with_a_damaged_id_is_reported() {
    let setup = Setup::new();
    let db = setup.db();
    let id = setup.id(List::Items, 1);
    let row = row_of(&db, List::Items, id);
    let bytes = body(&db, row);
    let mut wrong = *id.as_bytes();
    wrong[3] ^= 1;
    let wrong_id = Uuid::from_bytes(wrong);
    for stored in [wrong.to_vec(), wrong[..15].to_vec()] {
        db.execute("UPDATE entry SET id = ?2 WHERE rowid = ?1", params![row, stored]).unwrap();
        let page = setup.open();
        assert_eq!(page.list(List::Items).len(), 2);
        assert_eq!(page.damaged().len(), 1);
        assert_eq!(page.damaged()[0].id, Uuid::from_slice(&stored).ok());
        for id in [id, wrong_id] {
            assert!(setup.change(vec![Change::Remove { list: List::Items, id }]).is_some());
            assert!(setup.change(vec![Change::Replace { list: List::Items, entry: stroke(id, 1) }]).is_some());
        }
        assert_eq!(body(&db, row), bytes);
    }
}

#[test]
fn a_row_with_a_damaged_list_number_is_reported() {
    let setup = Setup::new();
    let db = setup.db();
    let id = setup.id(List::Lines, 0);
    let row = row_of(&db, List::Lines, id);
    let bytes = body(&db, row);
    for number in [3, 129, -1, i64::MIN] {
        db.execute("UPDATE entry SET list = ?2 WHERE rowid = ?1", [row, number]).unwrap();
        let page = setup.open();
        assert_eq!(page.damaged().len(), 1);
        assert_eq!((page.damaged()[0].list, page.damaged()[0].id), (None, Some(id)));
        assert_eq!(page.list(List::Items), setup.page.list(List::Items));
        assert_eq!(page.list(List::Lines), &setup.page.list(List::Lines)[1..]);
        assert_eq!(setup.change(vec![Change::Remove { list: List::Lines, id }]), Some(Error::NoSuchEntry(id)));
        assert_eq!(setup.change(vec![new_ink()]), None);
        db.execute("DELETE FROM entry WHERE list = 0 AND id NOT IN (?1, ?2, ?3)", {
            let items = setup.page.list(List::Items);
            [items[0].id(), items[1].id(), items[2].id()]
        })
        .unwrap();
        assert_eq!(body(&db, row), bytes);
    }
}

/// A typed line and the item that draws it share an id, so damage to one of them must
/// not stop the writer from changing the other.
#[test]
fn half_of_a_typed_line_can_be_changed_when_the_other_half_is_damaged() {
    let id = Uuid::new_v4();
    let item = |x: u64| Entry::parse(&format!(r#"{{"kind":"line","line":"{id}","x":{x}}}"#)).unwrap();
    for (hurt, fine, new) in [(List::Items, List::Lines, entry(id, "new")), (List::Lines, List::Items, item(2))] {
        let setup = Setup::new();
        let db = setup.db();
        let both = vec![add(List::Lines, entry(id, "old"), Place::End), add(List::Items, item(1), Place::End)];
        assert_eq!(setup.change(both), None);
        let (row, bytes) = damage(&db, hurt, id);
        assert_eq!(setup.change(vec![Change::Replace { list: fine, entry: new.clone() }]), None);
        let page = setup.open();
        assert_eq!(page.list(fine).last(), Some(&new));
        assert_eq!(page.damaged().len(), 1);
        assert_eq!(body(&db, row), bytes);
        // The same id anywhere else is still refused.
        assert_eq!(setup.change(vec![add(List::Hints, entry(id, "hint"), Place::End)]), Some(Error::EntryExists(id)));
    }
}

/// Flips bytes in the file itself, as a failing disk would, and not through SQLite.
#[test]
fn a_byte_flipped_in_the_file_itself_costs_one_entry() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let mut page = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    // The last one is so long that SQLite spreads it over many blocks of the file. Each
    // block starts with the number of the next, so damage there breaks the chain.
    let noise: String = (0..1000).map(|_| Uuid::new_v4().to_string()).collect();
    for text in ["one", "two", &noise] {
        library.change(page.id(), vec![add(List::Items, entry(Uuid::new_v4(), text), Place::End)]);
    }
    library.save().unwrap();
    page = library.page(page.id()).unwrap();
    drop(library);

    let file = folder.path().join("library.sqlite");
    let db = open_db(folder.path());
    let mut targets = vec![];
    for (i, entry) in page.list(List::Items).iter().enumerate() {
        let bytes = body(&db, row_of(&db, List::Items, entry.id().unwrap()));
        let tail = bytes[bytes.len() - 20..].to_vec();
        targets.push((i, tail));
    }
    db.pragma_update(None, "journal_mode", "delete").unwrap();
    drop(db);
    let good = std::fs::read(&file).unwrap();
    let mut spots = vec![];
    for (i, tail) in targets {
        let at = good.windows(tail.len()).position(|part| part == tail).unwrap();
        spots.push((i, at + 10));
        if i == 2 {
            // The first 4 bytes of the last block of the chain say 0: there is no next one.
            // Those of the block before it lead here.
            let block = 4096;
            let here = (at / block + 1) as u32;
            let link = good.chunks(block).position(|chunk| chunk[..4] == here.to_be_bytes()).unwrap();
            spots.push((i, link * block));
        }
    }
    for (i, at) in spots {
        let mut bad = good.clone();
        bad[at] ^= 0x7f;
        std::fs::write(&file, &bad).unwrap();
        let library = Library::open(folder.path()).unwrap();
        let shown = library.page(page.id()).unwrap();
        assert_eq!(shown.damaged().len(), 1, "entry {i}, byte {at}");
        let mut expected = page.list(List::Items).to_vec();
        let id = expected.remove(i).id().unwrap();
        assert_eq!(shown.list(List::Items), expected);
        // The page still takes ink, and the damaged bytes stay where they are.
        library.change(page.id(), vec![Change::Remove { list: List::Items, id }]);
        library.change(page.id(), vec![new_ink()]);
        library.save().unwrap();
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert!(matches!(rejected[0].why, Error::Damaged(_)));
        // A line may share its id with a damaged item, so looking at that item must not
        // stop the line from being saved.
        library.change(page.id(), vec![add(List::Lines, entry(id, "typed"), Place::End)]);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        let shown = library.page(page.id()).unwrap();
        assert_eq!((shown.list(List::Items).len(), shown.list(List::Lines).len()), (3, 1));
        assert_eq!(shown.damaged().len(), 1);
        drop(library);
        let after = std::fs::read(&file).unwrap();
        let near = &bad[at..at + 8];
        assert!(after.windows(8).any(|part| part == near), "entry {i}, byte {at}");
        for extra in ["library.sqlite-wal", "library.sqlite-shm"] {
            let _ = std::fs::remove_file(folder.path().join(extra));
        }
    }
}

#[test]
fn putting_a_damaged_page_in_another_library_takes_the_damaged_rows_along() {
    let setup = Setup::new();
    let db = setup.db();
    let (_, first) = damage(&db, List::Items, setup.id(List::Items, 0));
    let (_, last) = damage(&db, List::Items, setup.id(List::Items, 2));
    set_head(&db, b"{broken");
    let page = setup.open();

    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    library.new_notebook("Copy", None, None, std::slice::from_ref(&page)).unwrap();
    assert_eq!(library.page(page.id()).unwrap(), page);
    let copy = open_db(folder.path());
    assert_eq!(body(&copy, row_of(&copy, List::Items, setup.id(List::Items, 0))), first);
    assert_eq!(body(&copy, row_of(&copy, List::Items, setup.id(List::Items, 2))), last);
    assert_eq!(head(&copy), b"{broken");
    // They're still in the same order: the first one is before the good one.
    let order: Vec<Uuid> = copy
        .prepare("SELECT id FROM entry WHERE list = 0 ORDER BY place")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(order, [setup.id(List::Items, 0), setup.id(List::Items, 1), setup.id(List::Items, 2)]);
}

/// This version can't tell how a newer page works, so there is nothing it could show.
#[test]
fn a_damaged_page_from_a_newer_nibla_gives_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let id = Uuid::new_v4();
    let page = Page::parse(&format!(r#"{{"format":"nibla.page","version":7,"id":"{id}"}}"#)).unwrap();
    library.new_notebook("New", None, None, std::slice::from_ref(&page)).unwrap();
    let db = open_db(folder.path());
    let good = String::from_utf8(head(&db)).unwrap();
    for bad in [b"\xff".to_vec(), b"{".to_vec(), good.replace("version\":7", "version\":1").into_bytes()] {
        set_head(&db, &bad);
        assert!(matches!(library.page(id), Err(Error::Damaged(_))));
        assert_eq!(head(&db), bad);
    }
}
