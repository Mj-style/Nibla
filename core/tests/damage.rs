//! Opening pages after something saved was damaged on the disk. The rule: what can be read is
//! shown, and a page that is known to be damaged is never written to.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

use nibla_core::{Change, Entry, Error, Library, List, Page, Place, Uuid};
use rusqlite::{Connection, params};

const PAPER: &str = r##"{"kind":"plain","color":"#ffeeddff","pattern":"blank"}"##;
const LISTS: [List; 3] = [List::Items, List::Lines, List::Hints];
/// The size of a block of the file.
const BLOCK: usize = 4096;

fn entry(id: Uuid, text: &str) -> Entry {
    Entry::parse(&format!(r#"{{"id":"{id}","text":"{text}"}}"#)).unwrap()
}

fn stroke(id: Uuid, width: u64) -> Entry {
    Entry::parse(&format!(
        r##"{{"kind":"stroke","id":"{id}","tool":"pen","color":"#1a1a1aff","width":{width},"dash":"solid","start":1,"points":{{"x":[9000,210,-10],"y":[10,-15,5],"t":[0,4,4]}}}}"##
    ))
    .unwrap()
}

/// Text that doesn't get smaller when it's compressed.
fn noise(ids: usize) -> String {
    let mut noise = String::new();
    for _ in 0..ids {
        noise.push_str(&Uuid::new_v4().to_string());
    }
    noise
}

fn add(list: List, entry: Entry, place: Place) -> Change {
    Change::Add { list, entry, place }
}

fn new_ink() -> Change {
    add(List::Items, stroke(Uuid::new_v4(), 5), Place::End)
}

fn open_db(folder: &Path) -> Connection {
    let db = Connection::open(folder.join("library.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    // These tests write a lot, and none of it has to survive losing power.
    db.pragma_update(None, "synchronous", "off").unwrap();
    db
}

/// Puts everything in the library's one file, and gives back what is in it. Nothing may have
/// the library open.
fn bytes_in(folder: &Path) -> Vec<u8> {
    open_db(folder).pragma_update(None, "journal_mode", "delete").unwrap();
    std::fs::read(folder.join("library.sqlite")).unwrap()
}

/// Puts these bytes in the place of the library's file, as if nobody had opened it yet.
fn put_bytes(folder: &Path, bytes: &[u8]) {
    for extra in ["library.sqlite-wal", "library.sqlite-shm", NOTE] {
        let _ = std::fs::remove_file(folder.join(extra));
    }
    std::fs::write(folder.join("library.sqlite"), bytes).unwrap();
}

/// Sends every group of changes by itself, and gives back the ones that were refused. Nothing
/// may be left waiting.
fn send(library: &Library, page: Uuid, groups: &[Vec<Change>]) -> Vec<(Vec<Change>, Error)> {
    for changes in groups {
        library.change(page, changes.clone());
    }
    library.save().expect("nothing may wait because of damage");
    assert_eq!(library.trouble(), None);
    let mut refused = vec![];
    for rejected in library.take_rejected() {
        assert_eq!(rejected.page, page);
        refused.push((rejected.changes, rejected.why));
    }
    refused
}

/// A library with one page: three strokes, and two entries in each other list.
struct Setup {
    folder: tempfile::TempDir,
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
        assert_eq!(send(&library, page.id(), &[changes]), []);
        let page = library.page(page.id()).unwrap();
        assert_eq!(page.damage(), None);
        Setup { folder, page }
    }

    fn id(&self, list: List, i: usize) -> Uuid {
        self.page.list(list)[i].id().unwrap()
    }

    /// Opens the library anew, because it remembers which pages were damaged.
    fn library(&self) -> Library {
        Library::open(self.folder.path()).unwrap()
    }

    fn open(&self) -> Page {
        self.library().page(self.page.id()).unwrap()
    }

    fn db(&self) -> Connection {
        open_db(self.folder.path())
    }

    /// One edit of every kind, most of them to entries that are fine.
    fn edits(&self) -> Vec<Vec<Change>> {
        let mut edits = vec![vec![new_ink()]];
        for list in LISTS {
            edits.push(vec![add(list, entry(Uuid::new_v4(), "new"), Place::Start)]);
            for i in 0..2 {
                edits.push(vec![Change::Replace { list, entry: stroke(self.id(list, i), 9) }]);
                edits.push(vec![Change::Remove { list, id: self.id(list, i) }, new_ink()]);
            }
        }
        edits.push(vec![Change::Set { field: "bookmark".into(), json: Some("true".into()) }]);
        edits.push(vec![Change::Set { field: "paper".into(), json: Some(PAPER.into()) }]);
        edits
    }

    /// Sends every kind of edit, and expects all of them back and the file as it was. It tries
    /// that both on a page that was opened first and on one that wasn't.
    fn expect_read_only(&self, name: &str) {
        let before = bytes_in(self.folder.path());
        for is_opened_first in [true, false] {
            let library = self.library();
            if is_opened_first {
                let page = library.page(self.page.id()).unwrap();
                assert!(page.damage().is_some(), "{name}");
            }
            let edits = self.edits();
            let refused = send(&library, self.page.id(), &edits);
            assert_eq!(refused.len(), edits.len(), "{name}");
            for (sent, (changes, why)) in edits.iter().zip(refused) {
                assert_eq!(*sent, changes, "{name}: what is refused comes back whole");
                assert!(matches!(why, Error::Damaged(_)), "{name}: {why:?}");
            }
            let page = library.page(self.page.id()).unwrap();
            assert!(page.damage().is_some(), "{name}");
            assert!(!page.has_unsaved_changes(), "{name}");
            drop(library);
            let after = bytes_in(self.folder.path());
            // The first 100 bytes count how often the file was opened for writing.
            assert!(before[100..] == after[100..], "{name}: the file changed");
        }
    }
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

/// Breaks the middle of one row.
fn damage(db: &Connection, list: List, id: Uuid) {
    let row = row_of(db, list, id);
    let mut bytes = body(db, row);
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
    set_body(db, row, &bytes);
}

fn head(db: &Connection) -> Vec<u8> {
    db.query_row("SELECT CAST(head AS BLOB) FROM page", [], |row| row.get(0)).unwrap()
}

fn set_head(db: &Connection, head: &[u8]) {
    db.execute("UPDATE page SET head = CAST(?1 AS TEXT)", [head]).unwrap();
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

#[test]
fn one_flipped_byte_in_any_row_leaves_the_rest_open() {
    let setup = Setup::new();
    let db = setup.db();
    for list in LISTS {
        let id = setup.id(list, 1);
        let row = row_of(&db, list, id);
        let good = body(&db, row);
        let mut reported = 0;
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 1 << (i % 8);
            set_body(&db, row, &bad);
            let page = setup.open();
            if page.damage().is_none() {
                // A few bits in the first bytes don't matter for reading.
                assert_eq!(page, setup.page, "byte {i} changed the page and nobody noticed");
                continue;
            }
            reported += 1;
            assert_eq!(page.damaged().len(), 1);
            assert_eq!(page.damaged()[0].list, Some(list));
            assert_eq!(page.damaged()[0].id, Some(id));
            assert_eq!(page.damage(), Some(page.damaged()[0].why.as_str()));
            assert_eq!(page.damaged_head(), None);
            for other in LISTS {
                let mut expected = setup.page.list(other).to_vec();
                if other == list {
                    expected.remove(1);
                }
                assert_eq!(page.list(other), expected);
            }
        }
        assert!(reported >= good.len() - 4, "only {reported} of {} flips were reported", good.len());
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
    drop(db);
    setup.expect_read_only("checksum");
}

#[test]
fn a_page_with_every_row_damaged_opens_and_is_read_only() {
    let setup = Setup::new();
    let db = setup.db();
    for list in LISTS {
        for entry in setup.page.list(list) {
            damage(&db, list, entry.id().unwrap());
        }
    }
    set_head(&db, b"{broken");
    drop(db);
    let page = setup.open();
    assert_eq!(page.damaged().len(), 7);
    assert!(page.damaged_head().is_some());
    assert_eq!(page.list(List::Items), []);
    setup.expect_read_only("every row");
}

#[test]
fn a_damaged_page_head_still_shows_all_the_ink() {
    let setup = Setup::new();
    let db = setup.db();
    let good = head(&db);
    for i in 0..good.len() {
        // The highest bit makes text that is never valid.
        for flip in [1 << (i % 7), 0x80] {
            let mut bad = good.clone();
            bad[i] ^= flip;
            set_head(&db, &bad);
            let page = setup.open();
            for list in LISTS {
                assert_eq!(page.list(list), setup.page.list(list));
            }
            assert!(page.damaged().is_empty());
            // Whatever happened, the page can be shown and has all its fields.
            Page::parse(&page.to_json()).unwrap();
            assert_eq!(page.damage(), page.damaged_head());
            if flip == 0x80 {
                assert!(page.damaged_head().is_some(), "byte {i}");
            }
        }
    }
}

#[test]
fn a_page_with_a_damaged_head_is_read_only() {
    let setup = Setup::new();
    let good = String::from_utf8(head(&setup.db())).unwrap();
    let id = setup.page.id().to_string();
    for bad in [
        good.replacen('{', "[", 1),
        good.replace("\"paper\"", "\"pbper\""),
        good.replace("\"size\"", "\"sizd\""),
        good.replace("\"created\"", "\"creatde\""),
        good.replace("nibla.page", "nibla.pagf"),
        good.replace("\"version\":1", "\"version\":3"),
        good.replace(&id, &Uuid::new_v4().to_string()),
        String::new(),
    ] {
        assert_ne!(bad, good);
        set_head(&setup.db(), bad.as_bytes());
        assert!(setup.open().damaged_head().is_some(), "{bad}");
        setup.expect_read_only(&bad);
    }
    set_head(&setup.db(), b"\xff");
    setup.expect_read_only("not text");
}

/// Each of these leaves all entries readable but the ones it names.
#[test]
fn a_wrong_value_anywhere_makes_the_page_read_only() {
    for (sql, missing) in [
        ("body = CAST(substr(body, 1, 9) AS TEXT)", 1),
        ("body = CAST(body AS TEXT)", 0),
        ("body = 7", 1),
        ("id = CAST(id AS TEXT)", 1),
        ("id = zeroblob(16)", 1),
        ("id = NULL", 1),
        ("list = 3", 1),
        ("list = -1", 1),
        ("list = 1.5", 1),
        ("list = 'abc'", 1),
        ("place = 'abc'", 0),
        ("place = x'00'", 0),
        ("place = 0", 0),
        ("place = -9223372036854775807 - 1", 0),
    ] {
        let setup = Setup::new();
        let row = row_of(&setup.db(), List::Items, setup.id(List::Items, 1));
        without_type_checks(setup.folder.path(), &format!("UPDATE entry SET {sql} WHERE rowid = {row}"));
        let page = setup.open();
        assert!(page.damage().is_some(), "{sql}");
        assert_eq!((page.list(List::Items).len(), page.damaged().len()), (3 - missing, missing), "{sql}");
        for i in [0, 2] {
            assert!(page.list(List::Items).contains(&setup.page.list(List::Items)[i]), "{sql}");
        }
        assert_eq!(page.list(List::Lines), setup.page.list(List::Lines), "{sql}");
        if sql.starts_with("list") {
            assert_eq!((page.damaged()[0].list, page.damaged()[0].id), (None, Some(setup.id(List::Items, 1))));
        }
        setup.expect_read_only(sql);
    }
    for (sql, has_head) in [
        ("head = CAST(head AS BLOB)", true),
        ("head = x'ff7b'", false),
        ("head = 12345", false),
        ("deleted = 'x'", true),
        ("place = 'x'", true),
        ("version = 'x'", true),
        ("version = 1.5", true),
        ("version = 0", true),
        ("version = 9", true),
        ("changed = 'x'", true),
        ("changed = -5", true),
    ] {
        let setup = Setup::new();
        without_type_checks(setup.folder.path(), &format!("UPDATE page SET {sql}"));
        let page = setup.open();
        assert_eq!(page.damaged_head().is_none(), has_head, "{sql}");
        assert!(page.damaged().is_empty(), "{sql}");
        for list in LISTS {
            assert_eq!(page.list(list), setup.page.list(list), "{sql}");
        }
        Page::parse(&page.to_json()).unwrap();
        setup.expect_read_only(sql);
    }
}

/// A long row is a chain of blocks, and each starts with the number of the next. SQLite can't
/// read the row at all if that number is damaged.
#[test]
fn a_row_with_a_broken_chain_is_reported() {
    let setup = Setup::new();
    let id = Uuid::new_v4();
    let library = setup.library();
    assert_eq!(send(&library, setup.page.id(), &[vec![add(List::Items, entry(id, &noise(1000)), Place::End)]]), []);
    drop(library);
    let db = setup.db();
    let stored = body(&db, row_of(&db, List::Items, id));
    drop(db);
    let mut bytes = bytes_in(setup.folder.path());
    let tail = &stored[stored.len() - 20..];
    let at = bytes.windows(20).position(|part| part == tail).unwrap();
    let last = (at / BLOCK + 1) as u32;
    let link = bytes.chunks(BLOCK).position(|block| block[..4] == last.to_be_bytes()).unwrap() * BLOCK;
    bytes[link] ^= 0x7f;
    put_bytes(setup.folder.path(), &bytes);
    let page = setup.open();
    assert_eq!((page.damaged().len(), page.damaged()[0].id), (1, Some(id)));
    assert_eq!(page.list(List::Items), setup.page.list(List::Items));
    setup.expect_read_only("a broken chain");
}

#[test]
fn a_damaged_page_cannot_be_copied() {
    for sql in ["UPDATE entry SET body = x'00' WHERE rowid = 2", "UPDATE page SET head = '{'"] {
        let setup = Setup::new();
        assert_eq!(setup.db().execute(sql, []).unwrap(), 1);
        let page = setup.open();
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let notebook = library.new_notebook("Copies", None, None, &[]).unwrap();
        let good = Page::blank("null", PAPER).unwrap();
        let pages = [good, page];
        assert!(matches!(library.new_notebook("Copy", None, None, &pages), Err(Error::Damaged(_))));
        assert!(matches!(library.add_pages(notebook, Place::End, &pages), Err(Error::Damaged(_))));
        assert_eq!(library.contents(None).unwrap().len(), 1, "no half copy is left");
        assert_eq!(library.pages(notebook).unwrap(), []);
    }
}

/// This version can't tell how a newer page works, so there is nothing it could show.
#[test]
fn a_damaged_page_from_a_newer_nibla() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let id = Uuid::new_v4();
    let page = Page::parse(&format!(r#"{{"format":"nibla.page","version":7,"id":"{id}"}}"#)).unwrap();
    library.new_notebook("New", None, None, std::slice::from_ref(&page)).unwrap();
    let ink = || vec![new_ink()];
    assert_eq!(send(&library, id, &[ink()])[0].1, Error::NewerPage);
    let good = String::from_utf8(head(&open_db(folder.path()))).unwrap();
    for bad in [b"\xff".to_vec(), b"{".to_vec(), good.replace("version\":7", "version\":1").into_bytes()] {
        set_head(&open_db(folder.path()), &bad);
        let library = Library::open(folder.path()).unwrap();
        assert!(matches!(library.page(id), Err(Error::Damaged(_))));
        assert!(matches!(send(&library, id, &[ink()])[0].1, Error::Damaged(_)));
        assert_eq!(head(&open_db(folder.path())), bad);
    }
    // If only the version in the table is damaged, the page's own fields still have it.
    set_head(&open_db(folder.path()), good.as_bytes());
    without_type_checks(folder.path(), "UPDATE page SET version = 'x'");
    let library = Library::open(folder.path()).unwrap();
    let page = library.page(id).unwrap();
    assert!(page.is_newer() && page.damage().is_some());
    assert!(matches!(send(&library, id, &[ink()])[0].1, Error::Damaged(_)));
}

#[test]
fn a_healthy_page_beside_a_damaged_one_still_saves() {
    let setup = Setup::new();
    damage(&setup.db(), List::Items, setup.id(List::Items, 1));
    let library = setup.library();
    let healthy = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Healthy", None, None, std::slice::from_ref(&healthy)).unwrap();
    // Everything waits together, and then goes to the disk in one go.
    let lock = setup.db();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    for _ in 0..20 {
        library.change(setup.page.id(), vec![new_ink()]);
        library.change(healthy.id(), vec![new_ink()]);
    }
    lock.execute_batch("COMMIT").unwrap();
    library.save().unwrap();
    let rejected = library.take_rejected();
    assert_eq!(rejected.len(), 20);
    assert!(rejected.iter().all(|rejected| rejected.page == setup.page.id()));
    drop(library);
    assert_eq!(setup.library().page(healthy.id()).unwrap().list(List::Items).len(), 20);
    assert_eq!(setup.open().list(List::Items).len(), 2);
}

#[test]
fn damage_that_appears_later_is_found_when_the_page_opens_again() {
    let setup = Setup::new();
    let library = setup.library();
    let page = setup.page.id();
    assert_eq!(send(&library, page, &[vec![new_ink()]]), []);
    damage(&setup.db(), List::Items, setup.id(List::Items, 1));
    assert_eq!(library.page(page).unwrap().damaged().len(), 1);
    let before = setup.open();
    assert!(matches!(send(&library, page, &[vec![new_ink()]])[..], [(_, Error::Damaged(_))]));
    drop(library);
    assert_eq!(setup.open(), before);
}

/// The library checked this page before, so it only meets the damage while it saves.
#[test]
fn damage_that_stops_a_save_makes_the_page_read_only() {
    let size = Change::Set { field: "size".into(), json: Some("null".into()) };
    for (sql, change) in [
        // "Invalid utf-8".
        ("UPDATE page SET head = CAST(x'ff' AS TEXT) WHERE num = 1", size.clone()),
        ("UPDATE page SET head = '{' WHERE num = 1", size),
        // A stroke near the row that a save writes. The first change is fine by itself.
        ("UPDATE entry SET body = x'00' WHERE rowid = 3", new_ink()),
        ("UPDATE entry SET id = zeroblob(16) WHERE rowid = 3", new_ink()),
    ] {
        let setup = Setup::new();
        let library = setup.library();
        let healthy = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Healthy", None, None, std::slice::from_ref(&healthy)).unwrap();
        for page in [setup.page.id(), healthy.id()] {
            assert_eq!(send(&library, page, &[vec![new_ink()]]), []);
        }
        let lock = setup.db();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert_eq!(lock.execute(sql, []).unwrap(), 1);
        let edits = [vec![new_ink()], vec![change], vec![new_ink()]];
        for edit in &edits {
            library.change(setup.page.id(), edit.clone());
        }
        let bookmark = Change::Set { field: "bookmark".into(), json: Some("true".into()) };
        library.change(healthy.id(), vec![bookmark]);
        lock.execute_batch("COMMIT").unwrap();
        library.save().unwrap();
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), edits.len(), "{sql}");
        for (sent, rejected) in edits.iter().zip(&rejected) {
            assert_eq!((rejected.page, &rejected.changes), (setup.page.id(), sent), "{sql}");
            assert!(matches!(rejected.why, Error::Damaged(_)), "{sql}: {:?}", rejected.why);
        }
        assert_eq!(library.page(healthy.id()).unwrap().field("bookmark"), Some("true"), "{sql}");
        assert!(library.page(setup.page.id()).unwrap().damage().is_some(), "{sql}");
    }
}

/// These numbers are allowed, but nothing comes after them. The next stroke must still find a
/// place and a row, and nothing may be handed back.
#[test]
fn the_largest_numbers_do_not_stop_a_save() {
    for sql in [
        "UPDATE entry SET place = 9223372036854775807 WHERE rowid = 3",
        "UPDATE entry SET rowid = 9223372036854775807 WHERE rowid = 3",
    ] {
        let setup = Setup::new();
        assert_eq!(setup.db().execute(sql, []).unwrap(), 1);
        let library = setup.library();
        for _ in 0..3 {
            assert_eq!(send(&library, setup.page.id(), &[vec![new_ink()]]), [], "{sql}");
        }
        drop(library);
        let page = setup.open();
        assert_eq!((page.damage(), page.list(List::Items).len()), (None, 6), "{sql}");
        assert_eq!(page.list(List::Items)[..3], *setup.page.list(List::Items), "{sql}");
    }
}

/// The index of the pages' ids can lead to no page, or to another one. The page still
/// opens with its own ink, and its edits must not end up on another page.
#[test]
fn an_index_that_leads_to_the_wrong_page_hides_no_ink() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let pages = [Page::blank("null", PAPER).unwrap(), Page::blank("null", PAPER).unwrap()];
    library.new_notebook("Test", None, None, &pages).unwrap();
    for page in &pages {
        assert_eq!(send(&library, page.id(), &[vec![new_ink()]]), []);
    }
    let first = library.page(pages[0].id()).unwrap();
    let second = library.page(pages[1].id()).unwrap();
    drop(library);
    let good = bytes_in(folder.path());
    // In the index the page's number, 2, comes right after its id.
    let mut key = pages[1].id().as_bytes().to_vec();
    key.push(2);
    let at = good.windows(17).position(|part| part == key).unwrap();
    for number in [1, 3] {
        let mut bad = good.clone();
        bad[at + 16] = number;
        put_bytes(folder.path(), &bad);
        let library = Library::open(folder.path()).unwrap();
        let page = library.page(pages[1].id()).unwrap();
        assert!(page.damage().is_some(), "number {number}");
        assert_eq!(page.list(List::Items), second.list(List::Items));
        let refused = send(&library, pages[1].id(), &[vec![new_ink()]]);
        assert!(matches!(refused[..], [(_, Error::Damaged(_))]), "{refused:?}");
        assert_eq!(library.page(pages[0].id()).unwrap(), first);
        drop(library);
        bytes_in(folder.path());
    }
}

/// A closed library as the bytes of its file. The first page has strokes, and so have the others
/// if asked for, in between.
struct Closed {
    page: Uuid,
    others: Vec<Uuid>,
    ids: Vec<Uuid>,
    bytes: Vec<u8>,
    /// The blocks of the table of entries and of its two indexes.
    trees: [Vec<usize>; 3],
}

type Ink = BTreeMap<Uuid, String>;

fn ink_of(page: &Page) -> Ink {
    let mut ink = Ink::new();
    for entry in page.list(List::Items) {
        ink.insert(entry.id().unwrap(), entry.json().to_owned());
    }
    ink
}

fn number_at(bytes: &[u8], at: usize) -> usize {
    u16::from_be_bytes([bytes[at], bytes[at + 1]]) as usize
}

/// Where the parts of a block start: the end of its header, and its cells.
fn cells(bytes: &[u8], block: usize) -> (usize, Vec<usize>) {
    let mut list = block + 8;
    if is_inner(bytes, block) {
        list += 4;
    }
    let mut cells = vec![];
    for i in 0..number_at(bytes, block + 3) {
        cells.push(block + number_at(bytes, list + 2 * i));
    }
    (list, cells)
}

fn is_inner(bytes: &[u8], block: usize) -> bool {
    [2, 5].contains(&bytes[block])
}

/// Adds the start of every block of a tree, given the start of its first block.
fn walk(bytes: &[u8], block: usize, found: &mut Vec<usize>) {
    found.push(block);
    if !is_inner(bytes, block) {
        return;
    }
    let mut links = cells(bytes, block).1;
    links.push(block + 8);
    for link in links {
        let number = u32::from_be_bytes(bytes[link..link + 4].try_into().unwrap()) as usize;
        walk(bytes, (number - 1) * BLOCK, found);
    }
}

impl Closed {
    fn new(count: usize, others: usize) -> Closed {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", PAPER).unwrap();
        let others: Vec<Page> = (0..others).map(|_| Page::blank("null", PAPER).unwrap()).collect();
        let notebook = library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
        library.add_pages(notebook, Place::End, &others).unwrap();
        let others: Vec<Uuid> = others.iter().map(Page::id).collect();
        let mut ids = vec![];
        for _ in 0..count {
            let id = Uuid::new_v4();
            ids.push(id);
            library.change(page.id(), vec![add(List::Items, stroke(id, 5), Place::End)]);
            for other in &others {
                library.change(*other, vec![new_ink()]);
            }
        }
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        drop(library);
        let bytes = bytes_in(folder.path());
        let db = open_db(folder.path());
        let mut trees = [vec![], vec![], vec![]];
        for (tree, name) in trees.iter_mut().zip(["entry", "sqlite_autoindex_entry_1", "sqlite_autoindex_entry_2"]) {
            let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
            let root: i64 = db.query_row(sql, [name], |row| row.get(0)).unwrap();
            walk(&bytes, (root as usize - 1) * BLOCK, tree);
        }
        Closed { page: page.id(), others, ids, bytes, trees }
    }

    fn flipped(&self, folder: &Path, at: usize, bit: usize) {
        let mut bytes = self.bytes.clone();
        bytes[at] ^= 1 << bit;
        put_bytes(folder, &bytes);
    }
}

#[derive(Default, Debug)]
struct Tally {
    tried: usize,
    closed: usize,
    read_only: usize,
    saved: usize,
    handed_back: usize,
}

/// Flips one bit, edits a page and opens the library again. Every stroke that could be read must
/// still be there, and every edit must be saved or handed back.
fn check_flip(closed: &Closed, folder: &Path, at: usize, bit: usize, tally: &mut Tally) {
    closed.flipped(folder, at, bit);
    let name = format!("block {}, byte {}, bit {bit}", at / BLOCK + 1, at % BLOCK);
    let library = Library::open(folder).unwrap();
    tally.tried += 1;
    let mut expected = Ink::new();
    let mut is_damaged = true;
    match library.page(closed.page) {
        Ok(page) => {
            expected = ink_of(&page);
            is_damaged = page.damage().is_some();
            assert!(is_damaged || expected.len() == closed.ids.len(), "{name}: hidden, and nothing says so");
        }
        Err(Error::Damaged(_)) => tally.closed += 1,
        Err(error) => panic!("{name}: {error:?}"),
    }
    if is_damaged {
        tally.read_only += 1;
    }
    let count = closed.ids.len();
    // Never the last one, because that is erased too.
    let id = |i: usize| closed.ids[(at * 7 + bit + i * 53) % (count - 1)];
    let longer = stroke(id(1), 5).with("note", &format!("\"{}\"", noise(20))).unwrap();
    let edits = [
        vec![new_ink()],
        vec![Change::Replace { list: List::Items, entry: longer }],
        vec![Change::Remove { list: List::Items, id: id(2) }, new_ink()],
        vec![add(List::Items, stroke(Uuid::new_v4(), 3), Place::After(id(3)))],
        vec![Change::Remove { list: List::Items, id: closed.ids[count - 1] }],
        vec![new_ink(), new_ink(), new_ink()],
    ];
    for edit in edits {
        let refused = send(&library, closed.page, std::slice::from_ref(&edit));
        if let [(changes, why)] = &refused[..] {
            assert_eq!(*changes, edit, "{name}");
            assert!(matches!(why, Error::Damaged(_)), "{name}: {why:?}");
            tally.handed_back += 1;
            continue;
        }
        assert!(refused.is_empty() && !is_damaged, "{name}: it wrote to a damaged page");
        tally.saved += 1;
        for change in edit {
            match change {
                Change::Add { entry, .. } | Change::Replace { entry, .. } => {
                    expected.insert(entry.id().unwrap(), entry.json().to_owned());
                }
                Change::Remove { id, .. } => {
                    expected.remove(&id);
                }
                Change::Set { .. } => {}
            }
        }
    }
    drop(library);
    let library = Library::open(folder).unwrap();
    if let Ok(page) = library.page(closed.page) {
        let after = ink_of(&page);
        for (id, json) in &expected {
            assert_eq!(after.get(id), Some(json), "{name}: ink vanished");
        }
        return;
    }
    assert!(expected.is_empty(), "{name}: the page opened before, but not any more");
}

/// Checks flips in all of these spots, on a few threads.
fn check_flips(closed: &Closed, spots: &[usize], name: &str) -> Tally {
    let mut total = Tally::default();
    std::thread::scope(|scope| {
        let mut threads = vec![];
        for part in spots.chunks(spots.len().div_ceil(4)) {
            threads.push(scope.spawn(move || {
                let folder = tempfile::tempdir().unwrap();
                let mut tally = Tally::default();
                for &at in part {
                    check_flip(closed, folder.path(), at, (at * 5 + at / 8) % 8, &mut tally);
                }
                tally
            }));
        }
        for thread in threads {
            let tally = thread.join().unwrap();
            total.tried += tally.tried;
            total.closed += tally.closed;
            total.read_only += tally.read_only;
            total.saved += tally.saved;
            total.handed_back += tally.handed_back;
        }
    });
    println!("{name}: {total:?}");
    total
}

/// Inner blocks tell SQLite which block holds which rows, so one wrong bit there can hide many.
#[test]
fn a_flipped_bit_in_an_inner_block_never_costs_ink() {
    let closed = Closed::new(300, 0);
    for (tree, name) in closed.trees.iter().zip(["table", "index on places", "index on ids"]) {
        let mut spots = vec![];
        for &block in tree {
            if !is_inner(&closed.bytes, block) {
                continue;
            }
            let (list, cells) = cells(&closed.bytes, block);
            // The numbers of free room, the last link, the list of cells, and the start of each.
            spots.extend(block + 5..list + 2 * cells.len());
            for cell in cells {
                spots.extend(cell..cell + 6);
            }
        }
        assert!(spots.len() > 10, "there are inner blocks");
        let tally = check_flips(&closed, &spots, name);
        assert!(tally.read_only * 10 > tally.tried * 7, "{name}: {tally:?}");
    }
}

#[test]
fn a_flipped_bit_in_a_block_with_rows_never_costs_ink() {
    let closed = Closed::new(60, 0);
    for (tree, name) in closed.trees.iter().zip(["table", "index on places", "index on ids"]) {
        let mut spots = vec![];
        for &block in tree {
            if is_inner(&closed.bytes, block) {
                continue;
            }
            let (list, cells) = cells(&closed.bytes, block);
            // The kind of block, how many cells it has, and where it has free room.
            spots.extend(block..block + 8);
            spots.extend((list..list + 2 * cells.len()).step_by(3));
            for cell in cells.iter().step_by(4) {
                spots.extend((*cell..(cell + 28).min(block + BLOCK)).step_by(3));
            }
        }
        let tally = check_flips(&closed, &spots, name);
        assert!(tally.read_only * 10 > tally.tried * 7, "{name}: {tally:?}");
    }
}

/// SQLite gives a new row the number after the last one. If damage makes the last number of all
/// smaller, and that row belongs to another page, then new ink could land on a row that is there.
#[test]
fn a_damaged_row_number_of_another_page_costs_no_ink() {
    let closed = Closed::new(100, 1);
    let last = *closed.trees[0].last().unwrap();
    let cell = *cells(&closed.bytes, last).1.last().unwrap();
    // A cell starts with its length, which takes one byte or two, and then the row's number.
    let start = if closed.bytes[cell] < 0x80 { cell + 1 } else { cell + 2 };
    let folder = tempfile::tempdir().unwrap();
    for bit in 0..16 {
        closed.flipped(folder.path(), start + bit / 8, bit % 8);
        let library = Library::open(folder.path()).unwrap();
        let mut expected =
            [ink_of(&library.page(closed.page).unwrap()), ink_of(&library.page(closed.others[0]).unwrap())];
        assert_eq!(expected[0].len(), 100, "this page is fine");
        for _ in 0..5 {
            let ink = stroke(Uuid::new_v4(), 5);
            if send(&library, closed.page, &[vec![add(List::Items, ink.clone(), Place::End)]]).is_empty() {
                expected[0].insert(ink.id().unwrap(), ink.json().to_owned());
            }
        }
        drop(library);
        let library = Library::open(folder.path()).unwrap();
        for (page, expected) in [closed.page, closed.others[0]].into_iter().zip(&expected) {
            let after = ink_of(&library.page(page).unwrap());
            for (id, json) in expected {
                assert_eq!(after.get(id), Some(json), "bit {bit}");
            }
        }
    }
}

/// Damage to a line of one page in the index on ids can send SQLite's search for a stroke of
/// another page there. New ink must not land on the row it leads to.
#[test]
fn a_search_that_leads_to_another_page_never_changes_it() {
    let closed = Closed::new(30, 2);
    let folder = tempfile::tempdir().unwrap();
    put_bytes(folder.path(), &closed.bytes);
    let library = Library::open(folder.path()).unwrap();
    let (damaged, edited) = (closed.others[0], closed.others[1]);
    let first = ink_of(&library.page(damaged).unwrap());
    let ids: Vec<Uuid> = ink_of(&library.page(edited).unwrap()).into_keys().collect();
    drop(library);
    let mut refused_in = 0;
    for id in first.keys() {
        // In the index on ids, the number of the page is the byte before the id. The table has
        // the entry's place there.
        let index = &closed.trees[2];
        let is_in_index = |at: usize| index.contains(&(at / BLOCK * BLOCK));
        let at = closed.bytes.windows(16).enumerate().find(|(at, part)| part == id.as_bytes() && is_in_index(*at));
        let at = at.unwrap().0 - 1;
        for bit in 0..3 {
            closed.flipped(folder.path(), at, bit);
            let library = Library::open(folder.path()).unwrap();
            let Ok(page) = library.page(edited) else { continue };
            let mut expected = ink_of(&page);
            let mut refused = 0;
            for round in 0..6 {
                let ink = stroke(Uuid::new_v4(), 5);
                let mut edits = vec![(vec![add(List::Items, ink.clone(), Place::End)], ink)];
                for id in &ids {
                    let ink = stroke(*id, 100 + round);
                    edits.push((vec![Change::Replace { list: List::Items, entry: ink.clone() }], ink));
                }
                for (edit, ink) in edits {
                    match &send(&library, edited, &[edit])[..] {
                        [] => {
                            expected.insert(ink.id().unwrap(), ink.json().to_owned());
                        }
                        [(_, Error::Damaged(_))] => refused += 1,
                        other => panic!("byte {at}, bit {bit}: {other:?}"),
                    }
                }
            }
            if refused > 0 {
                refused_in += 1;
            }
            drop(library);
            let library = Library::open(folder.path()).unwrap();
            let after = ink_of(&library.page(edited).unwrap());
            for (id, json) in &expected {
                assert_eq!(after.get(id), Some(json), "byte {at}, bit {bit}: a saved edit is missing");
            }
            // One line of its index is damaged, and all its rows are fine.
            assert_eq!(ink_of(&library.page(damaged).unwrap()), first, "byte {at}, bit {bit}");
        }
    }
    assert!(refused_in > 0, "some of this damage was met");
}

/// The first block holds the SQL of every table. The page opens, but SQLite can't save to it.
#[test]
fn an_error_that_never_passes_hands_the_edits_back() {
    let closed = Closed::new(5, 0);
    let folder = tempfile::tempdir().unwrap();
    let name = b"REFERENCES page (num)";
    let at = closed.bytes.windows(name.len()).position(|part| part == name).unwrap() + 11;
    for bit in 0..3 {
        closed.flipped(folder.path(), at, bit);
        let library = Library::open(folder.path()).unwrap();
        assert_eq!(library.page(closed.page).unwrap().list(List::Items).len(), 5);
        for _ in 0..2 {
            let refused = send(&library, closed.page, &[vec![new_ink()]]);
            assert!(matches!(refused[..], [(_, Error::Damaged(_))]), "bit {bit}: {refused:?}");
        }
    }
}

#[test]
fn a_page_opens_whole_when_both_indexes_are_damaged() {
    let closed = Closed::new(300, 0);
    let folder = tempfile::tempdir().unwrap();
    for which in [0, 1, 2] {
        let mut bytes = closed.bytes.clone();
        for tree in &closed.trees[1..] {
            let leaves: Vec<usize> = tree.iter().copied().filter(|block| !is_inner(&bytes, *block)).collect();
            // The kind of block becomes one that doesn't exist.
            bytes[leaves[which * (leaves.len() - 1) / 2]] ^= 0x40;
        }
        put_bytes(folder.path(), &bytes);
        let library = Library::open(folder.path()).unwrap();
        let page = library.page(closed.page).unwrap();
        assert!(page.damage().is_some());
        assert_eq!(page.damaged(), []);
        let ids: Vec<Uuid> = page.list(List::Items).iter().map(|entry| entry.id().unwrap()).collect();
        assert_eq!(ids, closed.ids, "all the ink, in the order it was drawn");
        let refused = send(&library, closed.page, &[vec![new_ink()]]);
        assert!(matches!(refused[..], [(_, Error::Damaged(_))]), "{refused:?}");
    }
}

/// A block also says where it has free room. If that is wrong, SQLite can put a new page's ink
/// where it can't be found, or write one stroke over another.
#[test]
fn an_added_page_is_read_back_before_it_counts() {
    let closed = Closed::new(40, 0);
    let folder = tempfile::tempdir().unwrap();
    let mut refused = 0;
    for tree in &closed.trees {
        let last = *tree.last().unwrap();
        for at in last + 1..last + 8 {
            for bit in 0..8 {
                closed.flipped(folder.path(), at, bit);
                let library = Library::open(folder.path()).unwrap();
                let mut json = Page::blank("null", PAPER).unwrap().to_json();
                let ink: Vec<String> = (0..6).map(|_| stroke(Uuid::new_v4(), 5).json().to_owned()).collect();
                json = json.replace("\"items\":[]", &format!("\"items\":[{}]", ink.join(",")));
                let new = Page::parse(&json).unwrap();
                match library.new_notebook("Import", None, None, std::slice::from_ref(&new)) {
                    Ok(_) => {
                        let read = library.page(new.id()).unwrap();
                        assert_eq!(
                            (read.damage(), read.list(List::Items)),
                            (None, new.list(List::Items)),
                            "{at} {bit}"
                        );
                    }
                    Err(Error::Damaged(_)) => {
                        refused += 1;
                        assert_eq!(library.page(new.id()), Err(Error::NoSuchPage(new.id())), "{at} {bit}");
                    }
                    Err(error) => panic!("{at} {bit}: {error:?}"),
                }
            }
        }
    }
    assert!(refused > 0, "some of this damage was met");
}

/// Another program may write ids in capitals, dates as 1.4e2 or extra spaces. That isn't damage,
/// so reading the new page back must not refuse it.
#[test]
fn an_oddly_written_page_can_be_added_and_changed() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let ink = stroke(Uuid::new_v4(), 5);
    let id = ink.id().unwrap().to_string();
    let odd = ink.json().replace(&id, &id.to_uppercase()).replace(":5", " :  5.0e0").replace(',', " , ");
    let json = Page::blank("null", PAPER).unwrap().to_json();
    let json = json.replace("\"items\":[]", &format!("\"items\": [ {odd} ]"));
    assert!(json.contains(&id.to_uppercase()) && json.contains("5.0e0"), "{json}");
    let page = Page::parse(&json).unwrap();
    library.new_notebook("Import", None, None, std::slice::from_ref(&page)).unwrap();
    assert!(send(&library, page.id(), &[vec![new_ink()]]).is_empty());
    let read = library.page(page.id()).unwrap();
    assert_eq!((read.damage(), read.list(List::Items).len()), (None, 2));
}

/// A row vanishes from the table after the page was opened, far from the row the edit writes.
/// The indexes still list it, so only looking it up in the table shows that it is gone.
#[test]
fn a_row_that_vanished_far_away_stops_the_save() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Notes", None, None, std::slice::from_ref(&page)).unwrap();
    let mut edits = vec![];
    for _ in 0..2000 {
        edits.push(new_ink());
    }
    assert!(send(&library, page.id(), &[edits]).is_empty());
    assert_eq!(library.page(page.id()).unwrap().list(List::Items).len(), 2000);

    // SQLite would remove the row from the indexes too, so they are hidden from it meanwhile.
    let steps = [
        "CREATE TABLE kept AS SELECT * FROM sqlite_schema WHERE tbl_name = 'entry';
         DELETE FROM sqlite_schema WHERE name LIKE 'sqlite_autoindex_entry%';
         UPDATE sqlite_schema SET sql = 'CREATE TABLE entry (page, list, place, id, body)'
         WHERE name = 'entry'",
        "DELETE FROM entry WHERE rowid = 1000",
        "UPDATE sqlite_schema SET sql = (SELECT sql FROM kept WHERE type = 'table')
         WHERE name = 'entry';
         INSERT INTO sqlite_schema SELECT * FROM kept WHERE type = 'index';
         DROP TABLE kept",
    ];
    for step in steps {
        // Each connection reads the list of tables and indexes anew.
        let db = Connection::open(folder.path().join("library.sqlite")).unwrap();
        db.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, false).unwrap();
        db.pragma_update(None, "writable_schema", true).unwrap();
        db.execute_batch(step).unwrap();
    }

    let handed_back = send(&library, page.id(), &[vec![new_ink()]]);
    assert_eq!(handed_back.len(), 1);
    assert!(matches!(handed_back[0].1, Error::Damaged(_)), "{:?}", handed_back[0].1);
    let page = library.page(page.id()).unwrap();
    assert!(page.damage().is_some());
    assert_eq!(page.list(List::Items).len(), 1999);
}

/// The note beside the database that says which pages were damaged when they were last opened.
const NOTE: &str = "library.damage";

const INDEXES: [&str; 7] = [
    "sqlite_autoindex_entry_1",
    "sqlite_autoindex_entry_2",
    "sqlite_autoindex_page_1",
    "sqlite_autoindex_page_2",
    "page_changed",
    "sqlite_autoindex_shelf_1",
    "shelf_parent",
];

/// A closed library with a few notebooks in folders, and the same number of strokes on each page.
struct Shelves {
    bytes: Vec<u8>,
    pages: Vec<Page>,
    notebooks: Vec<Uuid>,
    folders: Vec<Uuid>,
}

impl Shelves {
    fn new(strokes: usize) -> Shelves {
        Shelves::with_undone(strokes, 0)
    }

    /// After each stroke, this many more are added to the page and undone again. SQLite leaves
    /// their bytes in the file.
    fn with_undone(strokes: usize, undone: usize) -> Shelves {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let mut folders = vec![];
        let mut notebooks = vec![];
        let mut ids = vec![];
        for i in 0..4 {
            let outer = library.new_folder(&format!("Folder {i}"), None, None).unwrap();
            folders.push(outer);
            for j in 0..3 {
                let pages = [Page::blank("null", PAPER).unwrap(), Page::blank("null", PAPER).unwrap()];
                notebooks.push(library.new_notebook(&format!("Notebook {j}"), None, Some(outer), &pages).unwrap());
                ids.push(pages[0].id());
                ids.push(pages[1].id());
            }
        }
        for _ in 0..strokes {
            for id in &ids {
                library.change(*id, vec![new_ink()]);
                for _ in 0..undone {
                    let gone = Uuid::new_v4();
                    library.change(*id, vec![add(List::Items, stroke(gone, 5), Place::End)]);
                    // Saved in between, because otherwise the two could cancel out in memory.
                    library.save().unwrap();
                    library.change(*id, vec![Change::Remove { list: List::Items, id: gone }]);
                }
            }
        }
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        let mut pages = vec![];
        for id in ids {
            pages.push(library.page(id).unwrap());
        }
        drop(library);
        Shelves { bytes: bytes_in(folder.path()), pages, notebooks, folders }
    }

    /// The blocks of a table or an index.
    fn blocks(&self, name: &str) -> Vec<usize> {
        let folder = tempfile::tempdir().unwrap();
        put_bytes(folder.path(), &self.bytes);
        let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
        let root: i64 = open_db(folder.path()).query_row(sql, [name], |row| row.get(0)).unwrap();
        let mut blocks = vec![];
        walk(&self.bytes, (root as usize - 1) * BLOCK, &mut blocks);
        blocks
    }

    /// Every byte in these blocks that SQLite uses.
    fn used(&self, blocks: &[usize]) -> Vec<usize> {
        let mut used = vec![];
        for &block in blocks {
            let (list, cells) = cells(&self.bytes, block);
            used.extend(block..list + 2 * cells.len());
            used.extend(block + number_at(&self.bytes, block + 5)..block + BLOCK);
        }
        used
    }

    /// Opens every page once, as someone looking through their notes would.
    fn look_at_every_page(&self, folder: &Path) -> Vec<Result<Page, Error>> {
        let library = Library::open(folder).unwrap();
        self.pages.iter().map(|page| library.page(page.id())).collect()
    }

    /// Opens the library and each page, and checks that none hides ink without saying so. Gives
    /// back whether all of it is whole again.
    fn expect_nothing_hidden(&self, before: &[Result<Page, Error>], folder: &Path, name: &str) -> bool {
        let library = Library::open(folder).unwrap();
        let mut is_whole = true;
        for (page, before) in self.pages.iter().zip(before) {
            let after = match library.page(page.id()) {
                Ok(after) => after,
                Err(Error::Damaged(_)) if before.is_err() => {
                    is_whole = false;
                    continue;
                }
                Err(Error::NoSuchPage(_)) if matches!(before, Err(Error::NoSuchPage(_))) => {
                    is_whole = false;
                    continue;
                }
                Err(error) => panic!("{name}: a page doesn't open any more: {error:?}"),
            };
            if let Ok(before) = before {
                for (id, json) in ink_of(before) {
                    assert_eq!(ink_of(&after).get(&id), Some(&json), "{name}: ink vanished");
                }
            }
            if after.damage().is_some() {
                is_whole = false;
            } else {
                // The same strokes in the same order.
                assert!(after.list(List::Items) == page.list(List::Items), "{name}: nothing says so");
            }
        }
        is_whole
    }

    fn expect_all_listed(&self, library: &Library, name: &str) {
        let mut folders: Vec<Uuid> = library.contents(None).unwrap().iter().map(|listing| listing.id).collect();
        folders.sort_unstable();
        let mut expected = self.folders.clone();
        expected.sort_unstable();
        assert_eq!(folders, expected, "{name}");
        for (i, folder) in self.folders.iter().enumerate() {
            let inside: Vec<Uuid> = library.contents(Some(*folder)).unwrap().iter().map(|one| one.id).collect();
            assert_eq!(inside, self.notebooks[i * 3..i * 3 + 3], "{name}");
        }
        for (i, notebook) in self.notebooks.iter().enumerate() {
            let pages: Vec<Uuid> = library.pages(*notebook).unwrap().iter().map(|page| page.id).collect();
            assert_eq!(pages, [self.pages[i * 2].id(), self.pages[i * 2 + 1].id()], "{name}");
        }
    }
}

/// Small, repeatable random numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize % limit
    }
}

/// Says that this page was damaged, for damage that opening a page doesn't meet.
fn leave_note(folder: &Path, page: Uuid) {
    std::fs::write(folder.join(NOTE), format!("{page} 0\n")).unwrap();
}

/// The names of all files beside the database.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names = vec![];
    for file in std::fs::read_dir(folder).unwrap() {
        names.push(file.unwrap().file_name().into_string().unwrap());
    }
    names.sort_unstable();
    names
}

/// One wrong bit in an index. The next time the library opens, it is mended.
#[test]
fn a_flipped_bit_in_any_index_is_repaired_when_the_library_opens_again() {
    let shelves = Shelves::new(12);
    let mut random = Random(42);
    for name in INDEXES {
        let used = shelves.used(&shelves.blocks(name));
        let (mut noticed, mut rebuilt, mut refused) = (0, 0, 0);
        let tries = 40;
        for _ in 0..tries {
            let folder = tempfile::tempdir().unwrap();
            let (at, bit) = (used[random.below(used.len())], random.below(8));
            let name = format!("{name}, byte {at}, bit {bit}");
            let mut bytes = shelves.bytes.clone();
            bytes[at] ^= 1 << bit;
            put_bytes(folder.path(), &bytes);
            let before = shelves.look_at_every_page(folder.path());
            if folder.path().join(NOTE).exists() {
                noticed += 1;
            } else {
                leave_note(folder.path(), shelves.pages[0].id());
            }
            let is_whole = shelves.expect_nothing_hidden(&before, folder.path(), &name);
            if !folder.path().join("library.damaged-1.sqlite").exists() {
                // A few bits don't matter, such as those in room that isn't used any more.
                if !is_whole {
                    refused += 1;
                    println!("{name}: refused");
                }
                continue;
            }
            assert!(is_whole, "{name}: it was rebuilt, but something is still damaged");
            rebuilt += 1;
            let library = Library::open(folder.path()).unwrap();
            shelves.expect_all_listed(&library, &name);
            for page in &shelves.pages {
                assert!(send(&library, page.id(), &[vec![new_ink()]]).is_empty(), "{name}: it can be changed again");
            }
        }
        println!("{name}: {tries} flips, noticed by pages {noticed}, rebuilt {rebuilt}, refused {refused}");
        assert!(rebuilt * 2 > tries, "{name}: only {rebuilt} of {tries}");
        assert!(refused * 10 <= tries, "{name}: {refused} of {tries} stay damaged");
        if !name.contains("shelf") {
            assert!(noticed * 2 > tries, "{name}: only {noticed} of {tries}");
        }
    }
}

/// Damage anywhere, in one spot or two. A rebuild must never make a page look fine that isn't.
#[test]
fn a_rebuild_never_hides_what_the_damage_did() {
    let shelves = Shelves::new(12);
    let mut random = Random(7);
    let mut tables = vec![];
    for name in ["entry", "page", "shelf"] {
        tables.extend(shelves.used(&shelves.blocks(name)));
    }
    let mut indexes = vec![];
    for name in INDEXES {
        indexes.extend(shelves.used(&shelves.blocks(name)));
    }
    for (places, name) in
        [(vec![&tables], "a table"), (vec![&tables, &indexes], "both"), (vec![&indexes, &indexes], "two indexes")]
    {
        let (mut rebuilt, mut whole) = (0, 0);
        for _ in 0..80 {
            let folder = tempfile::tempdir().unwrap();
            let mut bytes = shelves.bytes.clone();
            let mut name = name.to_owned();
            for used in &places {
                let (at, bit) = (used[random.below(used.len())], random.below(8));
                bytes[at] ^= 1 << bit;
                name.push_str(&format!(", byte {at}, bit {bit}"));
            }
            put_bytes(folder.path(), &bytes);
            let before = shelves.look_at_every_page(folder.path());
            leave_note(folder.path(), shelves.pages[0].id());
            if shelves.expect_nothing_hidden(&before, folder.path(), &name) {
                whole += 1;
            }
            if folder.path().join("library.damaged-1.sqlite").exists() {
                rebuilt += 1;
            }
        }
        println!("{name}: 80 tries, rebuilt {rebuilt}, whole {whole}");
    }
}

/// An index with one wrong bit, so that a rebuild is due once the page was opened.
fn with_a_damaged_index(closed: &Closed, folder: &Path) -> Vec<u8> {
    let mut bytes = closed.bytes.clone();
    let leaf = closed.trees[1].iter().copied().rfind(|block| !is_inner(&bytes, *block)).unwrap();
    // The kind of block becomes one that doesn't exist.
    bytes[leaf] ^= 0x40;
    put_bytes(folder, &bytes);
    bytes
}

fn notice(closed: &Closed, folder: &Path) {
    let library = Library::open(folder).unwrap();
    for page in closed.others.iter().chain([&closed.page]) {
        library.page(*page).unwrap();
    }
    assert!(folder.join(NOTE).exists());
}

#[test]
fn the_damaged_library_is_kept_beside_the_new_one() {
    let closed = Closed::new(100, 1);
    let folder = tempfile::tempdir().unwrap();
    for round in 1..3 {
        let bad = with_a_damaged_index(&closed, folder.path());
        notice(&closed, folder.path());
        let library = Library::open(folder.path()).unwrap();
        let page = library.page(closed.page).unwrap();
        assert_eq!((page.damage(), page.list(List::Items).len()), (None, 100));
        drop(library);
        let mut expected = vec!["library.sqlite".to_owned()];
        for number in 1..=round {
            expected.insert(number - 1, format!("library.damaged-{number}.sqlite"));
        }
        assert_eq!(names_in(folder.path()), expected);
        let kept = std::fs::read(folder.path().join(&expected[round - 1])).unwrap();
        // The first 100 bytes count how often the file was opened for writing.
        assert!(kept[100..] == bad[100..], "nothing was written to it");
    }
}

/// Opening the library must not become slower because of damage that nobody has met.
#[test]
fn a_healthy_library_gets_no_note_and_no_copy() {
    let closed = Closed::new(20, 1);
    let folder = tempfile::tempdir().unwrap();
    put_bytes(folder.path(), &closed.bytes);
    for _ in 0..2 {
        let library = Library::open(folder.path()).unwrap();
        assert!(send(&library, closed.page, &[vec![new_ink()]]).is_empty());
        assert_eq!(library.page(closed.page).unwrap().damage(), None);
        assert!(library.page(Uuid::new_v4()).is_err());
        drop(library);
        assert_eq!(names_in(folder.path()), ["library.sqlite"]);
    }
}

/// A stroke that can't be read is copied as it is. So its page still says so, and the others are
/// mended.
#[test]
fn a_damaged_stroke_is_still_reported_after_a_rebuild() {
    let closed = Closed::new(60, 1);
    let folder = tempfile::tempdir().unwrap();
    with_a_damaged_index(&closed, folder.path());
    let db = open_db(folder.path());
    let sql = "SELECT min(rowid) FROM entry NOT INDEXED WHERE page = 2";
    let row: i64 = db.query_row(sql, [], |row| row.get(0)).unwrap();
    let mut bytes = body(&db, row);
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
    set_body(&db, row, &bytes);
    drop(db);
    notice(&closed, folder.path());
    let library = Library::open(folder.path()).unwrap();
    assert!(folder.path().join("library.damaged-1.sqlite").exists());
    assert_eq!(library.page(closed.page).unwrap().damage(), None);
    let page = library.page(closed.others[0]).unwrap();
    assert_eq!((page.damaged().len(), page.list(List::Items).len()), (1, 59));
    let refused = send(&library, closed.others[0], &[vec![new_ink()]]);
    assert!(matches!(refused[..], [(_, Error::Damaged(_))]), "{refused:?}");
}

/// Where the indexes are right and a row is wrong, rebuilding them from the row would make the
/// damage look like the truth.
#[test]
fn a_rebuild_is_refused_if_a_row_is_wrong_or_gone() {
    let closed = Closed::new(200, 1);
    let folder = tempfile::tempdir().unwrap();
    let table_leaf = *closed.trees[0].last().unwrap();
    let last = closed.others[0];
    // The last row: the sizes of its values come first, and then the values.
    let cell = *cells(&closed.bytes, table_leaf).1.last().unwrap();
    let start = closed.bytes[cell..].iter().position(|byte| *byte < 0x80).unwrap() + cell + 1;
    let start = closed.bytes[start..].iter().position(|byte| *byte < 0x80).unwrap() + start + 1;
    let values = start + closed.bytes[start] as usize;
    // It's on page 2, which takes one byte. The list is 0, which takes none. Then comes its place,
    // in six bytes of which the second counts the strokes.
    assert_eq!(closed.bytes[start + 1..start + 4], [1, 8, 5]);
    assert_eq!(closed.bytes[values..values + 3], [2, 0, 200]);
    let change = |bytes: &mut Vec<u8>, what: &str| {
        if what == "gone" {
            // The block says that it has one row less. Its last stroke is still in both indexes.
            bytes[table_leaf + 4] -= 1;
        } else if what == "on another page" {
            bytes[values] = 3;
        } else {
            bytes[values + 2] = 2;
            bytes[values + 6] = 1;
        }
        if what == "elsewhere, and its index is broken" {
            // The start of the index can't be read, but the end still shows where the row was.
            let first = closed.trees[1][1];
            assert!(!is_inner(bytes, first) && closed.trees[1].len() > 2);
            bytes[first] ^= 0x40;
        }
    };
    for what in ["gone", "on another page", "elsewhere", "elsewhere, and its index is broken"] {
        let mut bytes = closed.bytes.clone();
        change(&mut bytes, what);
        put_bytes(folder.path(), &bytes);
        for _ in 0..3 {
            let library = Library::open(folder.path()).unwrap();
            assert_eq!(library.page(closed.page).unwrap().list(List::Items).len(), 200, "{what}");
            let page = library.page(last).unwrap();
            assert!(page.damage().is_some(), "{what}");
            assert!(page.list(List::Items).len() >= 199, "{what}");
            assert!(folder.path().join(NOTE).exists(), "{what}: a rebuild was tried");
        }
        assert!(!folder.path().join("library.damaged-1.sqlite").exists(), "{what}");
        assert!(bytes_in(folder.path())[100..] == bytes[100..], "{what}");
    }
}

/// Changes one value in a table, and puts every index back as it was. Then the row is wrong, and
/// only the indexes still tell.
#[test]
fn an_index_that_is_right_stops_a_rebuild_from_a_wrong_row() {
    let shelves = Shelves::new(12);
    for (table, change) in [
        ("shelf", "parent = 5 WHERE num = 2"),
        ("shelf", "parent = 5 WHERE num = 4"),
        ("shelf", "parent = NULL WHERE num = 2"),
        ("shelf", "id = zeroblob(16) WHERE id = (SELECT max(id) FROM shelf)"),
        ("page", "deleted = 5 WHERE num = 3"),
        ("page", "deleted = 5 WHERE num = 2"),
        ("page", "notebook = 7, place = place * 8 WHERE num = 3"),
        ("page", "place = place * 8 WHERE num = 3"),
        ("page", "id = zeroblob(16) WHERE num = 3"),
        ("entry", "page = 9, place = place * 8 WHERE rowid = 30"),
        ("entry", "list = 1 WHERE rowid = 30"),
        ("entry", "place = place * 8 WHERE rowid = 30"),
        ("entry", "id = zeroblob(16) WHERE rowid = 30"),
    ] {
        let folder = tempfile::tempdir().unwrap();
        put_bytes(folder.path(), &shelves.bytes);
        assert_eq!(open_db(folder.path()).execute(&format!("UPDATE {table} SET {change}"), []), Ok(1));
        let mut bytes = bytes_in(folder.path());
        assert_eq!(bytes.len(), shelves.bytes.len());
        for index in INDEXES {
            for block in shelves.blocks(index) {
                bytes[block..block + BLOCK].copy_from_slice(&shelves.bytes[block..block + BLOCK]);
            }
        }
        put_bytes(folder.path(), &bytes);
        leave_note(folder.path(), shelves.pages[0].id());
        drop(Library::open(folder.path()).unwrap());
        assert!(!folder.path().join("library.damaged-1.sqlite").exists(), "{change}: it was rebuilt");
        assert!(bytes_in(folder.path())[100..] == bytes[100..], "{change}: the file changed");
    }
}

/// Makes a block unreadable: its kind becomes one that doesn't exist.
fn break_block(bytes: &mut [u8], block: usize) {
    bytes[block] ^= 0x40;
}

/// The lowest blocks of a tree, which hold its rows or lines.
fn leaves(bytes: &[u8], tree: &[usize]) -> Vec<usize> {
    tree.iter().copied().filter(|block| !is_inner(bytes, *block)).collect()
}

/// A stroke is gone from the table, and the line for it can't be read in either index. Nothing is
/// left that knows of it, so silence must not count as a yes.
#[test]
fn a_row_that_no_index_can_ask_for_keeps_the_page_marked() {
    let closed = Closed::new(200, 1);
    let folder = tempfile::tempdir().unwrap();
    for one in leaves(&closed.bytes, &closed.trees[1]) {
        for other in leaves(&closed.bytes, &closed.trees[2]) {
            let mut bytes = closed.bytes.clone();
            bytes[closed.trees[0].last().unwrap() + 4] -= 1;
            break_block(&mut bytes, one);
            break_block(&mut bytes, other);
            put_bytes(folder.path(), &bytes);
            for _ in 0..3 {
                let library = Library::open(folder.path()).unwrap();
                let page = library.page(closed.others[0]).unwrap();
                assert!(page.list(List::Items).len() >= 199);
                assert!(page.damage().is_some(), "blocks {one} and {other}: a stroke is gone and nothing says so");
            }
            assert!(!folder.path().join("library.damaged-1.sqlite").exists());
        }
    }
}

/// An undone stroke leaves its bytes in the block. One wrong bit in how many rows the block has
/// makes it a row again, but no index lists it.
#[test]
fn an_undone_stroke_does_not_come_back_without_a_word() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    for _ in 0..100 {
        assert!(send(&library, page.id(), &[vec![new_ink()]]).is_empty());
    }
    let undone = Uuid::new_v4();
    let add_it = vec![add(List::Items, stroke(undone, 5), Place::End)];
    assert!(send(&library, page.id(), &[add_it]).is_empty());
    assert!(send(&library, page.id(), &[vec![Change::Remove { list: List::Items, id: undone }]]).is_empty());
    let healthy = library.page(page.id()).unwrap();
    drop(library);
    let mut good = bytes_in(folder.path());
    let roots = |name: &str| {
        let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
        let root: i64 = open_db(folder.path()).query_row(sql, [name], |row| row.get(0)).unwrap();
        (root as usize - 1) * BLOCK
    };
    let (table, indexes) = (roots("entry"), INDEXES.map(roots));
    let mut tree = vec![];
    walk(&good, table, &mut tree);
    good[tree.last().unwrap() + 4] += 1;
    put_bytes(folder.path(), &good);
    let count = "SELECT count(*) FROM entry NOT INDEXED";
    assert_eq!(open_db(folder.path()).query_row(count, [], |row| row.get(0)), Ok(101), "the undone row is back");

    for (name, root) in INDEXES.iter().zip(indexes) {
        let mut tree = vec![];
        walk(&good, root, &mut tree);
        for leaf in leaves(&good, &tree) {
            let mut bytes = good.clone();
            break_block(&mut bytes, leaf);
            put_bytes(folder.path(), &bytes);
            leave_note(folder.path(), page.id());
            for _ in 0..2 {
                let shown = Library::open(folder.path()).unwrap().page(page.id());
                // If the page's own row can't be found, it doesn't open, and that says enough.
                let Ok(shown) = shown else { continue };
                if shown.damage().is_none() {
                    assert!(shown.list(List::Items) == healthy.list(List::Items), "{name}: nothing says so");
                }
            }
            assert!(!folder.path().join("library.damaged-1.sqlite").exists(), "{name}: it was rebuilt");
        }
    }
}

/// Wrong numbers of rows in every block of the table, in a library with many undone strokes, and a
/// block of one index or of both that can't be read.
#[test]
fn a_wrong_number_of_rows_is_never_made_to_look_right() {
    let shelves = Shelves::with_undone(8, 1);
    let mut random = Random(11);
    let table = leaves(&shelves.bytes, &shelves.blocks("entry"));
    let places = leaves(&shelves.bytes, &shelves.blocks("sqlite_autoindex_entry_1"));
    let ids = leaves(&shelves.bytes, &shelves.blocks("sqlite_autoindex_entry_2"));
    let changed = leaves(&shelves.bytes, &shelves.blocks("page_changed"));
    let folder = tempfile::tempdir().unwrap();
    for block in table {
        for bit in 0..4 {
            for broken in [vec![&places], vec![&ids], vec![&changed], vec![&places, &ids]] {
                let mut bytes = shelves.bytes.clone();
                bytes[block + 4] ^= 1 << bit;
                let mut name = format!("block {block}, bit {bit}");
                for leaves in broken {
                    let leaf = leaves[random.below(leaves.len())];
                    break_block(&mut bytes, leaf);
                    name.push_str(&format!(", leaf {leaf}"));
                }
                put_bytes(folder.path(), &bytes);
                let before = shelves.look_at_every_page(folder.path());
                leave_note(folder.path(), shelves.pages[0].id());
                shelves.expect_nothing_hidden(&before, folder.path(), &name);
                assert!(!folder.path().join("library.damaged-1.sqlite").exists(), "{name}: it was rebuilt");
            }
        }
    }
}

/// Changes one value in a table, and breaks the indexes that knew the right one. Then nothing can
/// confirm the value, so it must at least be possible, and hide nothing.
#[test]
fn a_value_that_no_index_confirms_must_not_hide_anything() {
    let shelves = Shelves::new(2);
    for (table, change, broken) in [
        ("page", "deleted = 0 WHERE num = 3", vec!["page_changed"]),
        ("page", "notebook = 7, place = place * 8 WHERE num = 3", vec!["sqlite_autoindex_page_2", "page_changed"]),
        ("page", "id = zeroblob(16) WHERE num = 3", vec!["sqlite_autoindex_page_1"]),
        ("shelf", "parent = 1 WHERE num = 1", vec!["shelf_parent"]),
        ("shelf", "parent = 3 WHERE num = 2", vec!["shelf_parent"]),
    ] {
        let folder = tempfile::tempdir().unwrap();
        put_bytes(folder.path(), &shelves.bytes);
        assert_eq!(open_db(folder.path()).execute(&format!("UPDATE {table} SET {change}"), []), Ok(1));
        let mut bytes = bytes_in(folder.path());
        for index in INDEXES {
            for block in shelves.blocks(index) {
                bytes[block..block + BLOCK].copy_from_slice(&shelves.bytes[block..block + BLOCK]);
            }
        }
        for index in broken {
            for leaf in leaves(&shelves.bytes, &shelves.blocks(index)) {
                break_block(&mut bytes, leaf);
            }
        }
        put_bytes(folder.path(), &bytes);
        leave_note(folder.path(), shelves.pages[0].id());
        drop(Library::open(folder.path()).unwrap());
        assert!(!folder.path().join("library.damaged-1.sqlite").exists(), "{change}: it was rebuilt");
    }
}

/// A stroke's place changed, and the line that knew the right one can't be read. But the lines around
/// that spot still show that the stroke doesn't belong there.
#[test]
fn a_place_that_does_not_fit_the_unread_spot_stops_a_rebuild() {
    // One block holds the lines of about 200 strokes, so the first page needs a few.
    let closed = Closed::new(500, 1);
    let folder = tempfile::tempdir().unwrap();
    put_bytes(folder.path(), &closed.bytes);
    // The first stroke of the first page goes to the end.
    let sql = "UPDATE entry SET place = place * 1000 WHERE rowid = (SELECT min(rowid) FROM entry)";
    assert_eq!(open_db(folder.path()).execute(sql, []), Ok(1));
    let mut bytes = bytes_in(folder.path());
    for block in closed.trees[1].iter().chain(&closed.trees[2]) {
        bytes[*block..block + BLOCK].copy_from_slice(&closed.bytes[*block..block + BLOCK]);
    }
    break_block(&mut bytes, leaves(&closed.bytes, &closed.trees[1])[0]);
    put_bytes(folder.path(), &bytes);
    for _ in 0..2 {
        let page = Library::open(folder.path()).unwrap().page(closed.page).unwrap();
        assert!(page.damage().is_some(), "the order changed and nothing says so");
    }
    assert!(!folder.path().join("library.damaged-1.sqlite").exists());
}

/// What a killed app leaves behind: a half-written copy, and a second name for the old library.
#[test]
fn what_an_unfinished_rebuild_left_does_no_harm() {
    let closed = Closed::new(60, 1);
    let folder = tempfile::tempdir().unwrap();
    with_a_damaged_index(&closed, folder.path());
    notice(&closed, folder.path());
    std::fs::write(folder.path().join("library.rebuild-1.sqlite"), &closed.bytes[..5000]).unwrap();
    std::fs::hard_link(folder.path().join("library.sqlite"), folder.path().join("library.damaged-1.sqlite")).unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = library.page(closed.page).unwrap();
    assert_eq!((page.damage(), page.list(List::Items).len()), (None, 60));
    drop(library);
    let names = names_in(folder.path());
    assert_eq!(names, ["library.damaged-1.sqlite", "library.damaged-2.sqlite", "library.sqlite"]);
}

/// Starts this same test in a second program, which only opens the library, and kills it.
#[test]
fn killing_the_app_during_a_rebuild_costs_nothing() {
    if let Ok(folder) = std::env::var("NIBLA_REBUILD_TEST_FOLDER") {
        println!("\nopening");
        drop(Library::open(folder).unwrap());
        return;
    }
    let closed = Closed::new(1500, 1);
    let mut unfinished = 0;
    for round in 0..12 {
        let folder = tempfile::tempdir().unwrap();
        with_a_damaged_index(&closed, folder.path());
        notice(&closed, folder.path());
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "killing_the_app_during_a_rebuild_costs_nothing", "--nocapture"])
            .env("NIBLA_REBUILD_TEST_FOLDER", folder.path())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map(Result::unwrap);
        lines.find(|line| line == "opening").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(round * 8));
        child.kill().unwrap();
        child.wait().unwrap();
        if !folder.path().join("library.damaged-1.sqlite").exists() {
            unfinished += 1;
        }
        let library = Library::open(folder.path()).unwrap();
        for (page, count) in [(closed.page, 1500), (closed.others[0], 1500)] {
            let page = library.page(page).unwrap();
            assert_eq!((page.damage(), page.list(List::Items).len()), (None, count), "round {round}");
        }
        for name in names_in(folder.path()) {
            assert!(!name.contains("rebuild"), "round {round}: {name} is left");
        }
    }
    println!("{unfinished} of 12 were killed before the new library was in place");
    assert!(unfinished > 1, "it was killed in the middle of some");
}
