//! Listing folders, notebooks and pages after the disk damaged one of them. The rule: every other
//! one is listed as before, and the damaged one is listed too, so nobody thinks it has vanished.

use std::path::Path;

use nibla_core::{Error, Kind, Library, Listing, Page, PageListing, Uuid};
use rusqlite::Connection;

const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;
/// The size of a block of the file.
const BLOCK: usize = 4096;
/// The last shelf and the last page that `Setup` makes before the healthy ones that follow.
const WEEK_1: i64 = 3;
const SECOND_PAGE: i64 = 2;

fn blank() -> Page {
    Page::blank("null", PAPER).unwrap()
}

/// Everything that can be listed, asked for with the ids from before the damage.
#[derive(Debug, Clone, PartialEq)]
struct Lists {
    home: Vec<Listing>,
    math: Vec<Listing>,
    deleted: Vec<Listing>,
    week_1: Vec<PageListing>,
    week_1_deleted: Vec<PageListing>,
    week_2: Vec<PageListing>,
    diary: Vec<PageListing>,
}

/// A closed library:
///
/// - Folder "Math" (1), with notebooks "Week 1" (3, pages 1 to 4, of which 4 is deleted) and
///   "Week 2" (4, pages 5 and 6)
/// - Folder "Empty" (2)
/// - Notebook "Diary" (5, page 7)
/// - Notebook "Old" (6, deleted)
struct Setup {
    folder: tempfile::TempDir,
    bytes: Vec<u8>,
    math: Uuid,
    week_1: Uuid,
    week_2: Uuid,
    diary: Uuid,
    before: Lists,
}

impl Setup {
    fn new() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let math = library.new_folder("Math", Some("#ff8800ff"), None).unwrap();
        library.new_folder("Empty", None, None).unwrap();
        let pages = [blank(), blank(), blank(), blank()];
        let week_1 = library.new_notebook("Week 1", Some("#0000ffff"), Some(math), &pages).unwrap();
        let week_2 = library.new_notebook("Week 2", None, Some(math), &[blank(), blank()]).unwrap();
        let diary = library.new_notebook("Diary", None, None, &[blank()]).unwrap();
        let old = library.new_notebook("Old", None, None, &[]).unwrap();
        library.delete_pages(&[pages[3].id()]).unwrap();
        library.delete(&[old]).unwrap();
        drop(library);
        // Puts everything in the library's one file.
        open_db(folder.path()).pragma_update(None, "journal_mode", "delete").unwrap();
        let bytes = std::fs::read(folder.path().join("library.sqlite")).unwrap();
        let nothing = Lists {
            home: vec![],
            math: vec![],
            deleted: vec![],
            week_1: vec![],
            week_1_deleted: vec![],
            week_2: vec![],
            diary: vec![],
        };
        let mut setup = Setup { folder, bytes, math, week_1, week_2, diary, before: nothing };
        setup.before = setup.lists("before");
        assert_eq!((setup.before.home.len(), setup.before.math.len(), setup.before.deleted.len()), (3, 2, 1));
        assert_eq!((setup.before.week_1.len(), setup.before.week_2.len()), (3, 2));
        setup
    }

    fn db(&self) -> Connection {
        open_db(self.folder.path())
    }

    fn library(&self) -> Library {
        Library::open(self.folder.path()).unwrap()
    }

    /// Puts these bytes in the place of the library's file.
    fn put(&self, bytes: &[u8]) {
        for extra in ["library.sqlite-wal", "library.sqlite-shm"] {
            let _ = std::fs::remove_file(self.folder.path().join(extra));
        }
        std::fs::write(self.folder.path().join("library.sqlite"), bytes).unwrap();
    }

    fn lists(&self, name: &str) -> Lists {
        let library = self.library();
        let shelves = |listed: Result<Vec<Listing>, Error>| listed.unwrap_or_else(|why| panic!("{name}: {why:?}"));
        let pages = |listed: Result<Vec<PageListing>, Error>| listed.unwrap_or_else(|why| panic!("{name}: {why:?}"));
        Lists {
            home: shelves(library.contents(None)),
            math: shelves(library.contents(Some(self.math))),
            deleted: shelves(library.deleted()),
            week_1: pages(library.pages(self.week_1)),
            week_1_deleted: pages(library.deleted_pages(self.week_1)),
            week_2: pages(library.pages(self.week_2)),
            diary: pages(library.pages(self.diary)),
        }
    }

    /// The first block of a table or index. In a library this small it's the only one.
    fn block(&self, name: &str) -> usize {
        self.put(&self.bytes);
        let root: u32 = self
            .db()
            .query_row("SELECT rootpage FROM sqlite_schema WHERE name = ?1", [name], |row| row.get(0))
            .unwrap();
        let start = (root as usize - 1) * BLOCK;
        assert!([10, 13].contains(&self.bytes[start]), "{name} has one block");
        start
    }
}

fn open_db(folder: &Path) -> Connection {
    let db = Connection::open(folder.join("library.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    // These tests write a lot, and none of it has to survive losing power.
    db.pragma_update(None, "synchronous", "off").unwrap();
    db
}

/// Runs SQL with the tables' type checks off, because damage can also change the few bits that
/// say what kind of value a column holds.
fn without_type_checks(folder: &Path, sql: &str) {
    let swap = |from: &str, to: &str| {
        let db = open_db(folder);
        db.pragma_update(None, "writable_schema", true).unwrap();
        db.execute("UPDATE sqlite_schema SET sql = replace(sql, ?1, ?2) WHERE type = 'table'", [from, to]).unwrap();
    };
    swap(") STRICT", ") /*loose*/");
    let db = open_db(folder);
    db.pragma_update(None, "foreign_keys", false).unwrap();
    db.execute_batch(sql).unwrap();
    drop(db);
    swap(") /*loose*/", ") STRICT");
}

/// Where the record of one row lies in a block of a table, without its length and its number.
fn record_of(bytes: &[u8], block: usize, num: i64) -> std::ops::Range<usize> {
    let number = |at: usize| usize::from(bytes[at]) << 8 | usize::from(bytes[at + 1]);
    for cell in 0..number(block + 3) {
        let mut at = block + number(block + 8 + 2 * cell);
        // The length takes one or two bytes here, and the number one.
        let mut length = usize::from(bytes[at]);
        at += 1;
        if length >= 128 {
            length = (length - 128) << 7 | usize::from(bytes[at]);
            at += 1;
        }
        if i64::from(bytes[at]) == num {
            return at + 1..at + 1 + length;
        }
    }
    panic!("there is no row {num}");
}

/// Everything except the one with this id must be listed exactly as before.
fn expect_others(before: &[Listing], after: &[Listing], damaged: Uuid, name: &str) {
    let others = |list: &[Listing]| {
        let mut others = vec![];
        for listing in list {
            if listing.id != damaged {
                others.push(listing.clone());
            }
        }
        others
    };
    assert_eq!(others(before), others(after), "{name}");
}

#[test]
fn a_flipped_bit_in_a_notebooks_row_hides_nothing() {
    let setup = Setup::new();
    let block = setup.block("shelf");
    for at in record_of(&setup.bytes, block, WEEK_1) {
        for bit in 0..8 {
            let name = format!("byte {at}, bit {bit}");
            let mut bytes = setup.bytes.clone();
            bytes[at] ^= 1 << bit;
            setup.put(&bytes);
            let after = setup.lists(&name);
            expect_others(&setup.before.math, &after.math, setup.week_1, &name);
            assert_eq!(after.deleted, setup.before.deleted, "{name}");
            // If its folder is unclear, it may be shown in another place as well.
            expect_others(&setup.before.home, &after.home, setup.week_1, &name);
            // Its pages can all be opened.
            assert_eq!(after.week_1, setup.before.week_1, "{name}");
            assert_eq!(after.week_1_deleted, setup.before.week_1_deleted, "{name}");
            assert_eq!((&after.week_2, &after.diary), (&setup.before.week_2, &setup.before.diary), "{name}");

            let old = &setup.before.math[0];
            let new = after.math.iter().find(|listing| listing.id == setup.week_1).expect(&name);
            if new.damage.is_none() {
                // Only what has no second copy may change without a mark.
                let same = Listing {
                    name: new.name.clone(),
                    color: new.color.clone(),
                    created: new.created,
                    changed: new.changed,
                    ..old.clone()
                };
                assert_eq!(*new, same, "{name}");
            }
            assert_eq!(new.kind, Kind::Notebook, "{name}");
            assert_eq!(new.pages, 3, "{name}");
        }
    }
}

#[test]
fn a_flipped_bit_in_a_pages_row_hides_nothing() {
    let setup = Setup::new();
    let block = setup.block("page");
    let id = setup.before.week_1[1].id;
    let record = record_of(&setup.bytes, block, SECOND_PAGE);
    // The page's own fields are long and come last. Listing doesn't read them, so a few bits do.
    let fields = record.start + setup.bytes[record.clone()].iter().position(|byte| *byte == b'{').unwrap();
    for at in record {
        let bits = if at < fields { 0..8 } else { at % 8..at % 8 + 1 };
        for bit in bits {
            let name = format!("byte {at}, bit {bit}");
            let mut bytes = setup.bytes.clone();
            bytes[at] ^= 1 << bit;
            setup.put(&bytes);
            let after = setup.lists(&name);
            let mut expected = setup.before.clone();
            // The damaged page keeps its place and its id, but its date may be lost.
            assert_eq!(after.week_1.len(), 3, "{name}");
            expected.week_1[1] = after.week_1[1].clone();
            assert_eq!(after, expected, "{name}");
            assert_eq!(after.week_1[1].id, id, "{name}");
            if after.week_1[1].damage.is_none() {
                assert_eq!(after.week_1[1], setup.before.week_1[1], "{name}");
            }
        }
    }
}

/// This includes the bytes that say where the rows are, so more than one row can be lost at once.
#[test]
fn a_flipped_bit_anywhere_in_a_table_or_index_hides_no_notebook_or_page() {
    let names = [
        "shelf",
        "sqlite_autoindex_shelf_1",
        "shelf_parent",
        "page",
        "sqlite_autoindex_page_1",
        "sqlite_autoindex_page_2",
        "page_changed",
    ];
    // Side by side, because there are thousands of bytes to try.
    std::thread::scope(|scope| {
        for name in names {
            scope.spawn(move || flip_everywhere_in(name));
        }
    });
}

fn flip_everywhere_in(name: &str) {
    let setup = Setup::new();
    let block = setup.block(name);
    let cells = usize::from(setup.bytes[block + 3]) << 8 | usize::from(setup.bytes[block + 4]);
    let content = usize::from(setup.bytes[block + 5]) << 8 | usize::from(setup.bytes[block + 6]);
    let spots = (block..block + 8 + 2 * cells).chain(block + content..block + BLOCK);
    for at in spots {
        // One bit for each byte, a different one each time, keeps this test quick.
        let mut bytes = setup.bytes.clone();
        bytes[at] ^= 1 << (at % 8);
        setup.put(&bytes);
        let name = format!("{name}, byte {}", at - block);
        let after = setup.lists(&name);
        let has_shelf = |list: &[Listing], id| list.iter().any(|listing| listing.id == id);
        let has_page = |list: &[PageListing], id| list.iter().any(|page| page.id == id);
        for old in &setup.before.home {
            let is_there = has_shelf(&after.home, old.id) || after.home.iter().any(|new| new.damage.is_some());
            assert!(is_there, "{name}: {} vanished", old.name);
        }
        for old in &setup.before.math {
            let is_there = has_shelf(&after.math, old.id) || after.math.iter().any(|new| new.damage.is_some());
            assert!(is_there, "{name}: {} vanished", old.name);
        }
        assert!(after.home.len() >= 3 && after.math.len() >= 2, "{name}: {after:?}");
        let lists = [
            (&setup.before.week_1, &after.week_1),
            (&setup.before.week_2, &after.week_2),
            (&setup.before.diary, &after.diary),
        ];
        for (old, new) in lists {
            assert!(new.len() >= old.len(), "{name}: {new:?}");
            for page in old {
                let is_there = has_page(new, page.id) || new.iter().any(|page| page.damage.is_some());
                assert!(is_there, "{name}: a page vanished");
            }
        }
    }
}

/// A value that can't be right, in every copy of a column. The one that holds it is listed with a
/// mark, and the rest as before.
#[test]
fn a_wrong_value_in_any_column_of_a_notebook_is_marked() {
    let setup = Setup::new();
    for change in [
        "id = x'00'",
        "id = 7",
        "kind = 9",
        "kind = x'00'",
        "kind = 0",
        "name = x'ff41'",
        "name = CAST(x'ff41' AS TEXT)",
        "name = ''",
        "color = 'red'",
        "color = 5",
        "parent = 99",
        "parent = x'00'",
        "parent = 3",
        "parent = 4",
        "created = x'00'",
        "created = -1",
        "changed = x'00'",
        "changed = 1.5",
        "changed = -1",
        "changed = 9007199254740993",
        "deleted = 0",
        "deleted = -5",
        "deleted = x'00'",
    ] {
        setup.put(&setup.bytes);
        without_type_checks(setup.folder.path(), &format!("UPDATE shelf SET {change} WHERE num = {WEEK_1}"));
        let library = setup.library();
        let mut all = library.contents(None).expect(change);
        // Without a folder that exists, it goes to the home page.
        assert_eq!(all.len(), 3 + usize::from(change.starts_with("parent")), "{change}");
        all.extend(library.contents(Some(setup.math)).expect(change));
        assert_eq!(library.deleted().expect(change), setup.before.deleted, "{change}");
        let mut healthy = setup.before.home.clone();
        healthy.push(setup.before.math[1].clone());
        let mut damaged = vec![];
        for listing in all {
            if listing.damage.is_none() {
                assert_eq!(listing, healthy.remove(0), "{change}");
            } else {
                damaged.push(listing);
            }
        }
        assert!(healthy.is_empty(), "{change}: {healthy:?}");
        assert_eq!(damaged.len(), 1, "{change}");
        assert_eq!((damaged[0].kind, damaged[0].pages), (Kind::Notebook, 3), "{change}");
        // Whatever is damaged, its pages can be listed and opened.
        assert_eq!(library.pages(damaged[0].id).expect(change), setup.before.week_1, "{change}");
        assert_eq!(library.listing(damaged[0].id).expect(change), damaged[0], "{change}");
        assert_eq!(library.page(setup.before.week_1[0].id).unwrap().damage(), None, "{change}");
    }
}

#[test]
fn a_wrong_value_in_any_column_of_a_page_is_marked() {
    let setup = Setup::new();
    for change in [
        "id = x'00'",
        "id = 7",
        "deleted = 0",
        "deleted = x'00'",
        "changed = x'00'",
        "changed = 1.5",
        "changed = -1",
        "changed = 9007199254740993",
        "version = 0",
        "version = x'00'",
        "head = x'00'",
    ] {
        setup.put(&setup.bytes);
        without_type_checks(setup.folder.path(), &format!("UPDATE page SET {change} WHERE num = {SECOND_PAGE}"));
        let after = setup.lists(change);
        assert!(after.week_1[1].damage.is_some(), "{change}");
        assert_eq!(after.week_1[1].id, setup.before.week_1[1].id, "{change}");
        let mut expected = setup.before.clone();
        expected.week_1[1] = after.week_1[1].clone();
        // The notebook may say so too, because its date and its count come from its pages.
        expected.math[0] = after.math[0].clone();
        assert_eq!(after, expected, "{change}");
        if change == "changed = x'00'" {
            assert!(after.math[0].damage.is_some(), "{change}");
            assert_eq!(after.math[0].pages, 3);
        }
    }
}

#[test]
fn a_damaged_folder_still_opens() {
    let setup = Setup::new();
    for change in ["id = x'00'", "kind = 1", "kind = x'00'", "created = x'00'", "name = x'00'", "deleted = 0"] {
        setup.put(&setup.bytes);
        without_type_checks(setup.folder.path(), &format!("UPDATE shelf SET {change} WHERE num = 1"));
        let library = setup.library();
        let home = library.contents(None).expect(change);
        assert_eq!(home.len(), 3, "{change}");
        let folder = home.iter().find(|listing| listing.damage.is_some()).expect(change);
        assert_eq!(folder.kind, Kind::Folder, "{change}");
        let mut expected = setup.before.math.clone();
        for listing in &mut expected {
            listing.parent = Some(folder.id);
        }
        assert_eq!(library.contents(Some(folder.id)).expect(change), expected, "{change}");
        assert_eq!(library.pages(setup.week_1).expect(change), setup.before.week_1, "{change}");
    }
}

#[test]
fn every_row_damaged_still_lists_every_row() {
    let setup = Setup::new();
    let sql = "UPDATE shelf SET name = x'ff', created = x'00', changed = x'00'; UPDATE page SET changed = x'00'";
    without_type_checks(setup.folder.path(), sql);
    let after = setup.lists("every row");
    assert_eq!((after.home.len(), after.math.len(), after.deleted.len()), (3, 2, 1));
    for listing in after.home.iter().chain(&after.math).chain(&after.deleted) {
        assert!(listing.damage.is_some(), "{listing:?}");
    }
    let same_pages = [
        (after.week_1, setup.before.week_1),
        (after.week_1_deleted, setup.before.week_1_deleted),
        (after.week_2, setup.before.week_2),
        (after.diary, setup.before.diary),
    ];
    for (after, before) in same_pages {
        assert_eq!(after.len(), before.len());
        for (new, old) in after.iter().zip(before) {
            assert_eq!((new.id, new.changed, new.damage.is_some()), (old.id, 0, true));
        }
    }
}

/// Writes the same bytes over the ids in two rows, and in the index too if asked.
fn same_ids(setup: &Setup, table: &str, rows: [i64; 2], new_id: &[u8; 16], with_index: bool) {
    let mut bytes = setup.bytes.clone();
    let block = setup.block(table);
    for row in rows {
        let record = record_of(&setup.bytes, block, row);
        let id: Vec<u8> =
            setup.db().query_row(&format!("SELECT id FROM {table} WHERE num = ?1"), [row], |row| row.get(0)).unwrap();
        let in_row = record.start + bytes[record.clone()].windows(16).position(|part| part == id).unwrap();
        bytes[in_row..in_row + 16].copy_from_slice(new_id);
        if with_index {
            let index = setup.block(&format!("sqlite_autoindex_{table}_1"));
            let found = bytes[index..index + BLOCK].windows(16).position(|part| part == id).unwrap();
            bytes[index + found..index + found + 16].copy_from_slice(new_id);
        }
    }
    setup.put(&bytes);
}

#[test]
fn two_rows_with_the_same_damaged_id_are_both_listed() {
    let setup = Setup::new();
    for with_index in [false, true] {
        let name = format!("with the index: {with_index}");
        same_ids(&setup, "shelf", [WEEK_1, WEEK_1 + 1], &[0xab; 16], with_index);
        let library = setup.library();
        let math = library.contents(Some(setup.math)).unwrap();
        assert_eq!(math.len(), 2, "{name}");
        assert_eq!((math[0].name.as_str(), math[1].name.as_str()), ("Week 1", "Week 2"), "{name}");
        assert!(math[0].damage.is_some() && math[1].damage.is_some(), "{name}");
        // Each can be told from the other, and opens its own pages.
        assert_eq!(library.pages(math[0].id).unwrap(), setup.before.week_1, "{name}");
        assert_eq!(library.pages(math[1].id).unwrap(), setup.before.week_2, "{name}");
        assert_eq!(library.contents(None).unwrap(), setup.before.home, "{name}");
        drop(library);

        same_ids(&setup, "page", [1, 2], &[0xab; 16], with_index);
        let pages = setup.library().pages(setup.week_1).unwrap();
        assert_eq!(pages.len(), 3, "{name}");
        for i in 0..2 {
            // The page's own fields say its id too.
            assert_eq!(pages[i].id, setup.before.week_1[i].id, "{name}");
            assert!(pages[i].damage.is_some(), "{name}");
        }
        assert_eq!(pages[2], setup.before.week_1[2], "{name}");
    }
}

/// The same errors as in a healthy library, though the way to them is another one.
#[test]
fn damage_elsewhere_does_not_change_what_is_refused() {
    let setup = Setup::new();
    let library = setup.library();
    library.delete(&[setup.math]).unwrap();
    drop(library);
    without_type_checks(setup.folder.path(), "UPDATE shelf SET id = x'00' WHERE num = 5");
    let library = setup.library();
    let unknown = Uuid::new_v4();
    assert_eq!(library.contents(Some(unknown)), Err(Error::NotInLibrary(unknown)));
    assert_eq!(library.listing(unknown), Err(Error::NotInLibrary(unknown)));
    assert_eq!(library.pages(unknown), Err(Error::NotInLibrary(unknown)));
    assert_eq!(library.contents(Some(setup.week_1)), Err(Error::WrongKind(setup.week_1)));
    assert_eq!(library.pages(setup.math), Err(Error::WrongKind(setup.math)));
    assert_eq!(library.contents(Some(setup.math)), Err(Error::Deleted(setup.math)));
}

#[test]
fn folders_inside_each_other_are_listed_on_the_home_page() {
    let setup = Setup::new();
    without_type_checks(
        setup.folder.path(),
        "UPDATE shelf SET parent = 2 WHERE num = 1; UPDATE shelf SET parent = 1 WHERE num = 2",
    );
    let library = setup.library();
    let home = library.contents(None).unwrap();
    let mut names = vec![];
    for listing in &home {
        names.push((listing.name.as_str(), listing.damage.is_some()));
    }
    assert_eq!(names, [("Diary", false), ("Empty", true), ("Math", true)]);
    let math = library.contents(Some(setup.math)).unwrap();
    // What is in them is still there, and isn't damaged itself.
    assert_eq!(math[1..], setup.before.math[..]);
    assert_eq!(math[0].name, "Empty");
}

#[test]
fn listing_a_damaged_library_writes_nothing() {
    let setup = Setup::new();
    let sql = "UPDATE shelf SET id = x'00', parent = 99 WHERE num = 3; UPDATE page SET id = x'00', changed = x'00' WHERE num = 2";
    without_type_checks(setup.folder.path(), sql);
    let library = setup.library();
    let changes = setup.db();
    let version = |db: &Connection| db.pragma_query_value(None, "data_version", |row| row.get::<_, i64>(0)).unwrap();
    let before = version(&changes);
    let file = || {
        let mut all = vec![];
        for name in ["library.sqlite", "library.sqlite-wal"] {
            all.push(std::fs::read(setup.folder.path().join(name)).unwrap());
        }
        all
    };
    let bytes = file();
    for listing in library.contents(None).unwrap() {
        library.listing(listing.id).unwrap();
        if listing.kind == Kind::Notebook {
            library.pages(listing.id).unwrap();
            library.deleted_pages(listing.id).unwrap();
        } else {
            library.contents(Some(listing.id)).unwrap();
        }
    }
    library.deleted().unwrap();
    assert_eq!(version(&changes), before);
    assert!(file() == bytes, "the files changed");
}
