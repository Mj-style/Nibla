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

/// Runs SQL with the tables' type checks off, because damage can also change the few bits
/// that say what kind of value a column holds.
fn without_type_checks(folder: &Path, sql: &str) {
    let swap = |from: &str, to: &str| {
        let db = open_db(folder);
        db.pragma_update(None, "writable_schema", true).unwrap();
        db.execute("UPDATE sqlite_schema SET sql = replace(sql, ?1, ?2) WHERE type = 'table'", [from, to]).unwrap();
    };
    swap(") STRICT", ") /*loose*/");
    let changed = open_db(folder).execute(sql, []).unwrap();
    assert_eq!(changed, 1, "{sql}");
    swap(") /*loose*/", ") STRICT");
    let db = open_db(folder);
    let refused = db.execute("UPDATE shelf SET created = x'00'", []);
    assert!(refused.is_err(), "the checks are on again");
}

/// Sends every change by itself, saves them in one go, and expects that none is stuck.
fn send_all(library: &Library, page: &Page, changes: Vec<Change>) -> Vec<Error> {
    for change in changes {
        library.change(page.id(), vec![change]);
    }
    library.save().expect("nothing may wait because of damage");
    assert_eq!(library.trouble(), None);
    let mut reasons = vec![];
    for rejected in library.take_rejected() {
        reasons.push(rejected.why);
    }
    reasons
}

/// The ids in one list, as someone who opens the page sees them.
fn shown(library: &Library, page: &Page, list: List) -> Vec<Uuid> {
    let mut ids = vec![];
    for entry in library.page(page.id()).unwrap().list(list) {
        ids.push(entry.id().unwrap());
    }
    ids
}

/// Closes a library so that everything is in its one file, and gives back what is in it.
fn close(library: Library, folder: &Path) -> Vec<u8> {
    drop(library);
    open_db(folder).pragma_update(None, "journal_mode", "delete").unwrap();
    std::fs::read(folder.join("library.sqlite")).unwrap()
}

#[test]
fn a_head_that_is_not_text_only_refuses_changes_to_the_head() {
    let mut setup = Setup::new();
    let db = setup.db();
    let mut bad = head(&db);
    bad[5] = 0xff;
    for stored in [b"\xff".to_vec(), bad] {
        set_head(&db, &stored);
        let before = setup.open().list(List::Items).len();
        let set = Change::Set { field: "bookmark".into(), json: Some("true".into()) };
        let rejected = send_all(&setup.library, &setup.page, vec![set, new_ink(), new_ink(), new_ink()]);
        assert!(matches!(rejected[..], [Error::Damaged(_)]), "{rejected:?}");
        let folder = setup.folder.path().to_owned();
        drop(setup.library);
        setup.library = Library::open(&folder).unwrap();
        assert_eq!(setup.open().list(List::Items).len(), before + 3);
        assert_eq!(head(&db), stored);
    }
}

#[test]
fn a_head_with_the_wrong_type_still_takes_ink() {
    let good = "CAST(head AS BLOB)";
    for (value, is_good) in
        [(good, true), ("x'ff7b'", false), ("x'7b2200227d'", false), ("12345", false), ("1.50", false)]
    {
        let setup = Setup::new();
        let db = setup.db();
        without_type_checks(setup.folder.path(), &format!("UPDATE page SET head = {value}"));
        // The kind of value may change from bytes to text, but the bytes may not.
        let stored = |db: &Connection| -> (bool, Vec<u8>, i64) {
            db.query_row("SELECT typeof(head) IN ('text', 'blob'), CAST(head AS BLOB), changed FROM page", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap()
        };
        let before = stored(&db);
        // If everything in it can be read, nothing is lost, so there is nothing to report.
        assert_eq!(setup.open().damaged_head().is_none(), is_good, "{value}");
        assert_eq!(send_all(&setup.library, &setup.page, vec![new_ink(), new_ink()]), []);
        assert_eq!(setup.open().list(List::Items).len(), 5);
        let after = stored(&db);
        assert_eq!((after.0, &after.1), (before.0, &before.1), "{value}");
        if before.0 {
            assert!(after.2 > before.2, "{value}: the app must see that the page changed");
        }
        let set = Change::Set { field: "bookmark".into(), json: Some("true".into()) };
        assert_eq!(setup.change(vec![set]).is_none(), is_good, "{value}");
    }
}

/// Another number in the page's own row can have the wrong type too. `changed` can't be
/// raised then, but the ink counts more.
#[test]
fn a_page_row_that_cannot_be_written_still_takes_ink() {
    let setup = Setup::new();
    without_type_checks(setup.folder.path(), "UPDATE page SET deleted = 'x'");
    assert_eq!(send_all(&setup.library, &setup.page, vec![new_ink(), new_ink()]), []);
    assert_eq!(setup.open().list(List::Items).len(), 5);
}

/// The index that finds a row by its entry's id also has a copy of the row's number.
#[test]
fn an_index_that_leads_to_another_row_never_changes_that_row() {
    // The first time the other row holds another item. The second time it holds the typed
    // line that the item draws, which has the same id.
    for other_list in [List::Items, List::Lines] {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
        let id = Uuid::new_v4();
        let mut other = entry(Uuid::new_v4(), "other");
        let mut target = entry(id, "target");
        let mut new = entry(id, "new");
        if other_list == List::Lines {
            other = entry(id, "typed");
            target = Entry::parse(&format!(r#"{{"kind":"line","line":"{id}"}}"#)).unwrap();
            new = Entry::parse(&format!(r#"{{"kind":"line","line":"{id}","x":1}}"#)).unwrap();
        }
        let changes = vec![new_ink(), add(other_list, other.clone(), Place::End), add(List::Items, target, Place::End)];
        assert_eq!(send_all(&library, &page, changes), []);
        let mut bytes = close(library, folder.path());
        // Row 3 has this id, and in the index the row's number comes right after it.
        let mut key = id.as_bytes().to_vec();
        key.push(3);
        let at = bytes.windows(17).position(|part| part == key).unwrap();
        bytes[at + 16] = 2;
        std::fs::write(folder.path().join("library.sqlite"), &bytes).unwrap();

        let library = Library::open(folder.path()).unwrap();
        let before = library.page(page.id()).unwrap();
        let changes = vec![
            Change::Replace { list: List::Items, entry: new },
            Change::Remove { list: List::Items, id },
            new_ink(),
        ];
        let rejected = send_all(&library, &page, changes);
        assert!(matches!(rejected[..], [Error::Damaged(_), Error::Damaged(_)]), "{rejected:?}");
        let after = library.page(page.id()).unwrap();
        assert!(after.list(other_list).contains(&other));
        assert_eq!(after.list(List::Items)[..before.list(List::Items).len()], *before.list(List::Items));
        assert_eq!(after.list(List::Items).len(), before.list(List::Items).len() + 1);
    }
}

/// Adds so much ink in the same spots that the numbers between the rows run out, next to
/// the damaged second item, and checks that all of it is on the disk.
fn fill_the_gaps(library: &Library, page: &Page, name: &str) {
    let first = shown(library, page, List::Items)[0];
    let healthy = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Healthy", None, None, std::slice::from_ref(&healthy)).unwrap();
    let start = Uuid::new_v4();
    library.change(healthy.id(), vec![add(List::Items, stroke(start, 5), Place::End)]);
    let mut expected = vec![];
    let mut changes = vec![];
    for i in 0..120 {
        let id = Uuid::new_v4();
        expected.push(id);
        let place = match i % 3 {
            0 => Place::After(first),
            1 => Place::Start,
            _ => Place::End,
        };
        changes.push(add(List::Items, stroke(id, 5), place));
        // The same on a healthy page that is saved in the same go.
        library.change(healthy.id(), vec![add(List::Items, stroke(id, 5), Place::After(start))]);
    }
    assert_eq!(send_all(library, page, changes), [], "{name}");
    let after = shown(library, page, List::Items);
    for id in &expected {
        assert!(after.contains(id), "{name}: ink is missing");
    }
    // Damage on one page doesn't put ink on another page in the wrong order.
    expected.push(start);
    expected.rotate_right(1);
    expected[1..].reverse();
    assert_eq!(shown(library, &healthy, List::Items), expected, "{name}");
}

#[test]
fn ink_is_saved_when_a_damaged_row_cannot_be_moved() {
    for sql in [
        "body = CAST(substr(body, 1, 9) AS TEXT)",
        "body = CAST(body AS TEXT)",
        "body = 7",
        "id = CAST(id AS TEXT)",
        "place = 'abc'",
        "place = x'00'",
        "place = 9223372036854775807",
        "place = -9223372036854775807 - 1",
        "place = -4294967296",
    ] {
        let setup = Setup::new();
        let db = setup.db();
        let second = setup.id(List::Items, 1);
        let row = row_of(&db, List::Items, second);
        without_type_checks(setup.folder.path(), &format!("UPDATE entry SET {sql} WHERE rowid = {row}"));
        let stored = |db: &Connection| -> (Vec<u8>, Vec<u8>, String) {
            db.query_row(
                "SELECT CAST(id AS BLOB), CAST(body AS BLOB), typeof(body) FROM entry WHERE rowid = ?1",
                [row],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
        };
        let before = stored(&db);
        let page = setup.open();
        assert_eq!(page.list(List::Items).len() + page.damaged().len(), 3, "{sql}");
        fill_the_gaps(&setup.library, &setup.page, sql);
        // Ink that belongs right after the damaged row is saved too, or handed back.
        let id = Uuid::new_v4();
        let after = add(List::Items, stroke(id, 5), Place::After(second));
        let rejected = send_all(&setup.library, &setup.page, vec![after]);
        assert_ne!(rejected.is_empty(), !shown(&setup.library, &setup.page, List::Items).contains(&id), "{sql}");
        assert_eq!(stored(&db), before, "{sql}");
    }
}

#[test]
fn ink_is_saved_when_sqlite_cannot_read_a_row_it_has_to_move() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    let mut noise = String::new();
    for _ in 0..1000 {
        noise.push_str(&Uuid::new_v4().to_string());
    }
    let id = Uuid::new_v4();
    let changes = vec![new_ink(), add(List::Items, entry(id, &noise), Place::End), new_ink()];
    assert_eq!(send_all(&library, &page, changes), []);
    let db = open_db(folder.path());
    let stored = body(&db, row_of(&db, List::Items, id));
    drop(db);
    let mut bytes = close(library, folder.path());
    // A long row is a chain of blocks, and each starts with the number of the next.
    let tail = &stored[stored.len() - 20..];
    let at = bytes.windows(20).position(|part| part == tail).unwrap();
    let last = (at / 4096 + 1) as u32;
    let link = bytes.chunks(4096).position(|block| block[..4] == last.to_be_bytes()).unwrap() * 4096;
    bytes[link] ^= 0x7f;
    std::fs::write(folder.path().join("library.sqlite"), &bytes).unwrap();

    let library = Library::open(folder.path()).unwrap();
    assert_eq!(library.page(page.id()).unwrap().damaged().len(), 1);
    fill_the_gaps(&library, &page, "a broken chain");
    let shown = library.page(page.id()).unwrap();
    assert_eq!((shown.list(List::Items).len(), shown.damaged().len()), (122, 1));
    let after = close(library, folder.path());
    let block = &bytes[link..link + 4096];
    assert!(after.chunks(4096).any(|part| part == block), "the damaged bytes are still there");
}

/// Two kinds of damage at once: the last number is taken, and the rows can't be moved.
#[test]
fn ink_that_has_no_place_left_is_handed_back_at_once() {
    let setup = Setup::new();
    let db = setup.db();
    let (last, second) = (setup.id(List::Items, 2), setup.id(List::Items, 1));
    db.execute("UPDATE entry SET place = 9223372036854775807 WHERE id = ?1", [last]).unwrap();
    let row = row_of(&db, List::Items, second);
    without_type_checks(setup.folder.path(), &format!("UPDATE entry SET body = 'x' WHERE rowid = {row}"));
    let line = add(List::Lines, entry(Uuid::new_v4(), "fine"), Place::End);
    let rejected = send_all(&setup.library, &setup.page, vec![new_ink(), line]);
    assert!(matches!(rejected[..], [Error::Damaged(_)]), "{rejected:?}");
    let page = setup.open();
    assert_eq!((page.list(List::Items).len(), page.list(List::Lines).len()), (2, 3));
    // A place that names nothing is still the app's mistake, not damage.
    let nowhere = Uuid::new_v4();
    let lost = add(List::Items, stroke(Uuid::new_v4(), 5), Place::After(nowhere));
    assert_eq!(send_all(&setup.library, &setup.page, vec![lost]), [Error::NoSuchEntry(nowhere)]);
}

#[test]
fn a_row_whose_list_is_not_a_number_does_not_hide_the_page() {
    for value in ["'abc'", "x'01'", "1.5"] {
        let setup = Setup::new();
        let db = setup.db();
        let id = setup.id(List::Items, 1);
        let row = row_of(&db, List::Items, id);
        let bytes = body(&db, row);
        without_type_checks(setup.folder.path(), &format!("UPDATE entry SET list = {value} WHERE rowid = {row}"));
        let page = setup.open();
        assert_eq!(page.list(List::Items).len(), 2, "{value}");
        assert_eq!(page.list(List::Lines), setup.page.list(List::Lines));
        assert_eq!(page.damaged().len(), 1);
        assert_eq!((page.damaged()[0].list, page.damaged()[0].id), (None, Some(id)));
        assert_eq!(send_all(&setup.library, &setup.page, vec![new_ink()]), []);
        // Using its id again must not get stuck either.
        send_all(&setup.library, &setup.page, vec![add(List::Items, stroke(id, 5), Place::End)]);
        assert_eq!(body(&db, row), bytes);

        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        library.new_notebook("Copy", None, None, std::slice::from_ref(&page)).unwrap();
        let copy = library.page(page.id()).unwrap();
        assert_eq!((copy.damaged().len(), copy.damaged()[0].id), (1, Some(id)));
        let kept: i64 = open_db(folder.path())
            .query_row("SELECT count(*) FROM entry WHERE body = ?1", [&bytes], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, 1, "{value}");
    }
}

#[test]
fn a_copy_of_a_page_keeps_a_body_with_the_wrong_type() {
    for (value, is_good) in [("CAST(body AS TEXT)", true), ("CAST(substr(body, 1, 30) AS TEXT)", false), ("7", false)] {
        let setup = Setup::new();
        let db = setup.db();
        let id = setup.id(List::Items, 1);
        let row = row_of(&db, List::Items, id);
        without_type_checks(setup.folder.path(), &format!("UPDATE entry SET body = {value} WHERE rowid = {row}"));
        let stored: Vec<u8> =
            db.query_row("SELECT CAST(body AS BLOB) FROM entry WHERE rowid = ?1", [row], |row| row.get(0)).unwrap();
        // The checksum proves when the bytes are all right, whatever type they claim to be.
        let page = setup.open();
        assert_eq!(page.damaged().len(), usize::from(!is_good), "{value}");
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        library.new_notebook("Copy", None, None, std::slice::from_ref(&page)).unwrap();
        assert_eq!(library.page(page.id()).unwrap(), page);
        let copy = open_db(folder.path());
        assert_eq!(body(&copy, row_of(&copy, List::Items, id)), stored, "{value}");
    }
}

/// A closed library with one page of small strokes, as the bytes of its file.
struct Closed {
    folder: tempfile::TempDir,
    page: Uuid,
    ids: Vec<Uuid>,
    bytes: Vec<u8>,
}

impl Closed {
    fn new(count: usize) -> Closed {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
        let mut ids = vec![];
        let mut changes = vec![];
        for _ in 0..count {
            let id = Uuid::new_v4();
            ids.push(id);
            changes.push(add(List::Items, stroke(id, 5), Place::End));
        }
        assert_eq!(send_all(&library, &page, changes), []);
        let bytes = close(library, folder.path());
        Closed { folder, page: page.id(), ids, bytes }
    }

    /// Opens the library after flipping bits of one byte of its file.
    fn open_with(&self, at: usize, flip: u8) -> Library {
        for extra in ["library.sqlite-wal", "library.sqlite-shm"] {
            let _ = std::fs::remove_file(self.folder.path().join(extra));
        }
        let mut bytes = self.bytes.clone();
        bytes[at] ^= flip;
        std::fs::write(self.folder.path().join("library.sqlite"), bytes).unwrap();
        Library::open(self.folder.path()).unwrap()
    }

    fn page(&self, library: &Library) -> Page {
        library.page(self.page).unwrap()
    }

    /// Where the place of a stroke starts in the table's own row. Its id comes right after.
    fn place_of(&self, i: usize) -> usize {
        let mut key = ((i as i64 + 1) << 32).to_be_bytes()[2..].to_vec();
        key.extend(self.ids[i].as_bytes());
        // Neither index has these two next to each other in this order.
        self.bytes.windows(key.len()).position(|part| part == key).unwrap()
    }

    /// Where the row's own number is: before the header, which says how long it is itself.
    /// Gives back the first byte, and how many there are.
    fn number_of(&self, i: usize) -> (usize, usize) {
        let place = self.place_of(i);
        let mut number = vec![(i as u8 + 1) & 0x7f];
        if i + 1 > 0x7f {
            number.insert(0, ((i + 1) >> 7) as u8 | 0x80);
        }
        for header in 5..12 {
            let start = place - header - number.len();
            // The page's number is 1, and takes up no room after the header.
            if self.bytes[start..].starts_with(&number) && self.bytes[place - header] as usize == header {
                return (start, number.len());
            }
        }
        panic!("the row's number isn't where it should be");
    }
}

fn ids_of(page: &Page) -> Vec<Uuid> {
    page.list(List::Items).iter().map(|entry| entry.id().unwrap()).collect()
}

/// Makes changes one by one, and checks after each one and after opening the library again
/// that new ink is shown or handed back, and that no other ink disappeared.
fn check_nothing_vanishes(closed: &Closed, library: Library, changes: Vec<Change>, name: &str) -> usize {
    let mut expected: Vec<Uuid> = ids_of(&closed.page(&library));
    let mut handed_back = 0;
    for change in changes {
        library.change(closed.page, vec![change.clone()]);
        library.save().unwrap();
        assert_eq!(library.trouble(), None, "{name}");
        let rejected = library.take_rejected();
        if rejected.is_empty() {
            match &change {
                Change::Add { entry, .. } => expected.push(entry.id().unwrap()),
                Change::Remove { id, .. } => expected.retain(|other| other != id),
                _ => {}
            }
        } else {
            assert!(matches!(rejected[0].why, Error::Damaged(_)), "{name}: {:?}", rejected[0].why);
            handed_back += 1;
        }
        let shown = ids_of(&closed.page(&library));
        for id in &expected {
            assert!(shown.contains(id), "{name}: ink vanished after {change:?}");
        }
    }
    drop(library);
    let shown = ids_of(&closed.page(&Library::open(closed.folder.path()).unwrap()));
    for id in &expected {
        assert!(shown.contains(id), "{name}: ink vanished after opening again");
    }
    handed_back
}

/// SQLite gives a new row the number after the last one. If damage makes that last number
/// smaller, new ink would land on a number that is taken, or hide its neighbors.
#[test]
fn a_damaged_row_number_never_costs_new_or_old_ink() {
    let mut handed_back = 0;
    let mut sent = 0;
    for count in [6, 8, 300] {
        let closed = Closed::new(count);
        for row in [count - 1, count - 3] {
            let (start, length) = closed.number_of(row);
            for bit in 0..length * 8 {
                let name = format!("{count} strokes, row {row}, bit {bit}");
                let library = closed.open_with(start + bit / 8, 1 << (bit % 8));
                let mut changes = vec![new_ink(), new_ink(), new_ink()];
                changes.push(Change::Remove { list: List::Items, id: closed.ids[count - 2] });
                changes.push(Change::Replace { list: List::Items, entry: stroke(closed.ids[count - 4], 9) });
                changes.extend([new_ink(), new_ink()]);
                sent += changes.len();
                handed_back += check_nothing_vanishes(&closed, library, changes, &name);
            }
        }
    }
    println!("{handed_back} of {sent} changes were handed back");
    assert!(handed_back * 4 < sent, "most changes can still be made: {handed_back} of {sent} were handed back");
}

/// The same, with several strokes saved in one go.
#[test]
fn a_damaged_row_number_never_costs_ink_that_is_saved_together() {
    let closed = Closed::new(6);
    let (start, _) = closed.number_of(5);
    for bit in 0..8 {
        let library = closed.open_with(start, 1 << bit);
        let before = ids_of(&closed.page(&library));
        let mut sent = vec![];
        for _ in 0..200 {
            let id = Uuid::new_v4();
            sent.push(id);
            library.change(closed.page, vec![add(List::Items, stroke(id, 5), Place::End)]);
        }
        library.save().unwrap();
        for rejected in library.take_rejected() {
            assert!(matches!(rejected.why, Error::Damaged(_)));
            let Change::Add { entry, .. } = &rejected.changes[0] else { panic!() };
            sent.retain(|id| Some(*id) != entry.id());
        }
        drop(library);
        let shown = ids_of(&closed.page(&Library::open(closed.folder.path()).unwrap()));
        for id in before.iter().chain(&sent) {
            assert!(shown.contains(id), "bit {bit}");
        }
        assert!(sent.len() > 100, "bit {bit}: only {} of 200 were saved", sent.len());
    }
}

#[test]
fn erasing_a_stroke_never_erases_one_with_the_same_place() {
    let closed = Closed::new(4);
    // The second stroke gets the place of the third.
    let library = closed.open_with(closed.place_of(1) + 1, 1);
    assert_eq!(ids_of(&closed.page(&library)), closed.ids, "both are still fine");
    library.change(closed.page, vec![Change::Remove { list: List::Items, id: closed.ids[1] }]);
    library.save().unwrap();
    let rejected = library.take_rejected();
    assert!(rejected.iter().all(|rejected| matches!(rejected.why, Error::Damaged(_))));
    let shown = ids_of(&closed.page(&library));
    assert!(shown.contains(&closed.ids[2]), "the other stroke is still there");
    assert_eq!(shown.contains(&closed.ids[1]), !rejected.is_empty(), "handed back only if it wasn't erased");
    // Its neighbor can be erased, and nothing else goes with it.
    let changes = vec![Change::Remove { list: List::Items, id: closed.ids[2] }, new_ink()];
    assert_eq!(check_nothing_vanishes(&closed, library, changes, "after"), 0);
}

/// Every bit of the part of the page's row that says what kind of value each column holds.
#[test]
fn a_flipped_bit_in_the_type_of_a_page_column_never_closes_the_page() {
    let closed = Closed::new(3);
    let library = closed.open_with(0, 0);
    let good = closed.page(&library);
    drop(library);
    // The header has its own length, a type for each of 8 columns, and the last one takes
    // two bytes. The id comes first after it, because the number of the row isn't in it.
    let mut start = 0;
    for (at, part) in closed.bytes.windows(16).enumerate() {
        if part == closed.page.as_bytes() && at > 10 && closed.bytes[at - 10] == 10 {
            start = at - 10;
        }
    }
    assert!(start > 0);
    for (byte, column) in [(3, "notebook"), (4, "place"), (5, "deleted"), (6, "version"), (7, "changed")] {
        for bit in 0..8 {
            let name = format!("{column}, bit {bit}");
            let library = closed.open_with(start + byte, 1 << bit);
            let page = library.page(closed.page).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(page.list(List::Items), good.list(List::Items), "{name}");
            Page::parse(&page.to_json()).unwrap();
            assert_eq!(check_nothing_vanishes(&closed, library, vec![new_ink(), new_ink()], &name), 0, "{name}");
        }
    }
}

#[test]
fn a_page_whose_version_or_date_is_not_a_number_opens_as_it_was() {
    for sql in ["version = 'x'", "version = x'01'", "version = 1.5", "version = 0", "changed = 'x'", "changed = -5"] {
        let setup = Setup::new();
        without_type_checks(setup.folder.path(), &format!("UPDATE page SET {sql}"));
        let page = setup.open();
        assert_eq!(page.damaged_head(), None, "{sql}: its own fields say the same");
        assert_eq!(page.list(List::Items), setup.page.list(List::Items), "{sql}");
        Page::parse(&page.to_json()).unwrap();
        assert_eq!(send_all(&setup.library, &setup.page, vec![new_ink(), new_ink()]), [], "{sql}");
        assert_eq!(setup.open().list(List::Items).len(), 5, "{sql}");
    }
    // A page from a newer Nibla must not turn into one that this version writes on.
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let id = Uuid::new_v4();
    let page = Page::parse(&format!(r#"{{"format":"nibla.page","version":7,"id":"{id}"}}"#)).unwrap();
    library.new_notebook("New", None, None, std::slice::from_ref(&page)).unwrap();
    without_type_checks(folder.path(), "UPDATE page SET version = 'x'");
    assert!(library.page(id).unwrap().is_newer());
    assert_eq!(send_all(&library, &page, vec![new_ink()]), [Error::NewerPage]);
}

/// Two indexes list the entries of a page. One flipped bit in either must not hide ink.
#[test]
fn a_flipped_bit_in_an_index_never_hides_ink() {
    let closed = Closed::new(5);
    let place = (3_i64 << 32).to_be_bytes()[2..].to_vec();
    let id = closed.ids[2].as_bytes();
    // One index ends with the place and the row's number, and the other has the id, the
    // list (which is 0 and takes up no room) and the row's number.
    let mut spots = vec![];
    for key in [[&place[..], &[3]].concat(), [&id[..], &[3]].concat()] {
        for (at, part) in closed.bytes.windows(key.len()).enumerate() {
            if part == key {
                spots.extend(at - 5..at + key.len());
            }
        }
    }
    assert!(spots.len() >= 30, "both indexes were found");
    let mut opened = 0;
    for at in spots {
        for bit in 0..8 {
            let library = closed.open_with(at, 1 << bit);
            let Ok(page) = library.page(closed.page) else { continue };
            opened += 1;
            let shown = ids_of(&page);
            for id in &closed.ids {
                assert!(shown.contains(id) || !page.damaged().is_empty(), "byte {at}, bit {bit}: hidden");
            }
            check_nothing_vanishes(&closed, library, vec![new_ink(), new_ink()], &format!("byte {at}, bit {bit}"));
        }
    }
    println!("{opened} opened");
}

/// The index of the pages' ids can lead to no page, or to another one. Neither may show as
/// this page, and ink for this page must not end up on another one.
#[test]
fn an_index_that_leads_to_the_wrong_page_gives_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let pages = [Page::blank("null", PAPER).unwrap(), Page::blank("null", PAPER).unwrap()];
    library.new_notebook("Test", None, None, &pages).unwrap();
    for page in &pages {
        assert_eq!(send_all(&library, page, vec![new_ink()]), []);
    }
    let first = shown(&library, &pages[0], List::Items);
    let good = close(library, folder.path());
    // In the index the page's number, 2, comes right after its id.
    let mut key = pages[1].id().as_bytes().to_vec();
    key.push(2);
    let at = good.windows(17).position(|part| part == key).unwrap();
    for number in [1, 3] {
        let mut bad = good.clone();
        bad[at + 16] = number;
        std::fs::write(folder.path().join("library.sqlite"), &bad).unwrap();
        let library = Library::open(folder.path()).unwrap();
        assert!(matches!(library.page(pages[1].id()), Err(Error::Damaged(_))), "number {number}");
        let rejected = send_all(&library, &pages[1], vec![new_ink()]);
        assert!(matches!(rejected[..], [Error::Damaged(_)]), "{rejected:?}");
        assert_eq!(shown(&library, &pages[0], List::Items), first);
        close(library, folder.path());
    }
}
