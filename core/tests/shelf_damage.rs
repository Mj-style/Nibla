//! Listing folders, notebooks and pages after the disk damaged one of them. The rule: every other
//! one is listed as before, and the damaged one is listed too, so nobody thinks it has vanished.

use std::collections::{HashMap, HashSet};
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
    // The deleted notebook is on the home page, because nothing in its row vouches for its deletion.
    assert_eq!((after.home.len(), after.math.len(), after.deleted.len()), (4, 2, 0));
    for listing in after.home.iter().chain(&after.math) {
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

/// A small library with names of many lengths, because a name of 58 bytes or more has a length
/// that takes two bytes in its row, and one of 8,186 or more takes three.
struct LongNames {
    folder: tempfile::TempDir,
    bytes: Vec<u8>,
    live: Vec<Uuid>,
    trash: Vec<Uuid>,
    /// The pages that weren't deleted, and the ones that were.
    pages: [HashSet<Uuid>; 2],
}

/// What someone finds who opens every folder and notebook, starting at the home page.
#[derive(Default)]
struct Found {
    shelves: HashMap<Uuid, Listing>,
    trash: HashMap<Uuid, Listing>,
    pages: HashMap<Uuid, PageListing>,
    deleted_pages: HashMap<Uuid, PageListing>,
}

impl LongNames {
    fn new(names: &[String]) -> LongNames {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let (mut live, mut trash) = (vec![], vec![]);
        let mut all_pages = vec![];
        let mut deleted_pages = vec![];
        let holder = library.new_folder("Holder", None, None).unwrap();
        live.push(holder);
        for name in names {
            for color in [None, Some("#112233ff")] {
                for parent in [None, Some(holder)] {
                    let outer = library.new_folder(name, color, parent).unwrap();
                    let pages = [blank(), blank(), blank()];
                    let inner = library.new_notebook(name, color, Some(outer), &pages).unwrap();
                    library.delete_pages(&[pages[1].id()]).unwrap();
                    live.extend([outer, inner]);
                    for page in &pages {
                        all_pages.push(page.id());
                    }
                    deleted_pages.push(pages[1].id());
                    let old = library.new_folder(name, color, parent).unwrap();
                    library.delete(&[old]).unwrap();
                    trash.push(old);
                }
            }
        }
        drop(library);
        open_db(folder.path()).pragma_update(None, "journal_mode", "delete").unwrap();
        let bytes = std::fs::read(folder.path().join("library.sqlite")).unwrap();
        let deleted_pages: HashSet<Uuid> = deleted_pages.into_iter().collect();
        let mut live_pages = HashSet::new();
        for id in all_pages {
            if !deleted_pages.contains(&id) {
                live_pages.insert(id);
            }
        }
        LongNames { folder, bytes, live, trash, pages: [live_pages, deleted_pages] }
    }

    /// `None` if the library doesn't open at all, which says so to the writer.
    fn look(&self, bytes: &[u8], name: &str) -> Option<Found> {
        for extra in ["library.sqlite-wal", "library.sqlite-shm"] {
            let _ = std::fs::remove_file(self.folder.path().join(extra));
        }
        std::fs::write(self.folder.path().join("library.sqlite"), bytes).unwrap();
        let library = Library::open(self.folder.path()).ok()?;
        let mut found = Found::default();
        let mut next = vec![None];
        while let Some(folder) = next.pop() {
            for listing in library.contents(folder).unwrap_or_else(|why| panic!("{name}: {why:?}")) {
                if found.shelves.insert(listing.id, listing.clone()).is_some() {
                    continue;
                }
                if listing.kind == Kind::Folder {
                    next.push(Some(listing.id));
                    continue;
                }
                for page in library.pages(listing.id).unwrap_or_else(|why| panic!("{name}: {why:?}")) {
                    found.pages.insert(page.id, page);
                }
                for page in library.deleted_pages(listing.id).unwrap_or_else(|why| panic!("{name}: {why:?}")) {
                    found.deleted_pages.insert(page.id, page);
                }
            }
        }
        for listing in library.deleted().unwrap_or_else(|why| panic!("{name}: {why:?}")) {
            found.trash.insert(listing.id, listing);
        }
        Some(found)
    }

    /// Nothing healthy may be hidden, and nothing deleted may come back without a mark.
    /// `may_lose_pages` is for the one known case where pages can be missing: both indexes that know
    /// which pages a notebook has are damaged.
    fn check(&self, bytes: &[u8], name: &str, may_lose_pages: bool) {
        let Some(found) = self.look(bytes, name) else { return };
        // What lost its id is shown with another one.
        let mut strangers = 0;
        for (id, listing) in &found.shelves {
            if self.trash.contains(id) {
                assert!(listing.damage.is_some(), "{name}: a deleted one came back without a mark");
            }
            if !self.trash.contains(id) && !self.live.contains(id) {
                assert!(listing.damage.is_some(), "{name}: {listing:?}");
                strangers += 1;
            }
        }
        let mut lost = 0;
        for id in &self.live {
            if !found.shelves.contains_key(id) {
                assert!(!found.trash.contains_key(id), "{name}: a healthy one is in the trash: {:?}", found.trash[id]);
                lost += 1;
            }
        }
        assert!(lost <= strangers, "{name}: {lost} vanished, and {strangers} are new");

        let mut strangers = 0;
        for (id, page) in &found.pages {
            if self.pages[1].contains(id) {
                assert!(page.damage.is_some(), "{name}: a deleted page came back without a mark");
            } else if !self.pages[0].contains(id) {
                assert!(page.damage.is_some(), "{name}: {page:?}");
                strangers += 1;
            }
        }
        let mut lost = 0;
        for id in &self.pages[0] {
            if !found.pages.contains_key(id) {
                lost += 1;
            }
        }
        assert!(may_lose_pages || lost <= strangers, "{name}: {lost} pages vanished, and {strangers} are new");
    }

    /// Every block of a table or index, and for each the bytes in it that are used.
    fn used_bytes(&self, name: &str) -> Vec<usize> {
        std::fs::write(self.folder.path().join("library.sqlite"), &self.bytes).unwrap();
        let root: u32 = open_db(self.folder.path())
            .query_row("SELECT rootpage FROM sqlite_schema WHERE name = ?1", [name], |row| row.get(0))
            .unwrap();
        let number = |at: usize| usize::from(self.bytes[at]) << 8 | usize::from(self.bytes[at + 1]);
        let block = |at: usize| (number(at) << 16 | number(at + 2)).wrapping_sub(1) * BLOCK;
        let mut used = vec![];
        let mut next = vec![(root as usize - 1) * BLOCK];
        while let Some(start) = next.pop() {
            let is_leaf = self.bytes[start] >= 10;
            let head = if is_leaf { 8 } else { 12 };
            if !is_leaf {
                next.push(block(start + 8));
                for cell in 0..number(start + 3) {
                    next.push(block(start + number(start + head + 2 * cell)));
                }
            }
            used.extend(start..start + head + 2 * number(start + 3));
            used.extend(start + number(start + 5)..start + BLOCK);
        }
        used
    }
}

fn long_names() -> Vec<String> {
    vec![
        "n".repeat(20),
        "n".repeat(58),
        // This one looks like a color from its second letter on, and is as long as it takes to be
        // read as one if the length of the name loses its first byte.
        format!("n#11223344{}", "n".repeat(LOOKS_LIKE_COLOR - 10)),
        "n".repeat(9000),
    ]
}

/// The length of this name, 2 * 969 + 13, takes the bytes 0x8f and 0x1f. Without its first bit,
/// 0x0f says one letter of text, and 0x1f the nine letters of a color.
const LOOKS_LIKE_COLOR: usize = 969;

const SHELF_PARTS: [&str; 3] = ["shelf", "sqlite_autoindex_shelf_1", "shelf_parent"];
const PAGE_PARTS: [&str; 4] = ["page", "sqlite_autoindex_page_1", "sqlite_autoindex_page_2", "page_changed"];

/// The part of each row that says how long its columns are is the part that can make one column
/// look like another, so every bit of it is tried, and every other value that matters.
#[test]
fn a_damaged_length_in_a_row_with_a_long_name_hides_nothing() {
    std::thread::scope(|scope| {
        for name in long_names() {
            scope.spawn(move || damage_the_lengths(LongNames::new(&[name])));
        }
    });
}

fn damage_the_lengths(setup: LongNames) {
    for id in setup.live.iter().chain(&setup.trash) {
        // The row, not the index, has the id right after the lengths, and the name after it.
        let mut starts = vec![];
        for (at, part) in setup.bytes.windows(17).enumerate() {
            if part[..16] == *id.as_bytes() && b"nH".contains(&part[16]) {
                starts.push(at);
            }
        }
        for at in starts.into_iter().flat_map(|start| start - 14..start) {
            for bit in 0..8 {
                let mut bytes = setup.bytes.clone();
                bytes[at] ^= 1 << bit;
                setup.check(&bytes, &format!("{id}, byte {at}, bit {bit}"), false);
            }
            // A 9 says "the number 1", which takes more than one flipped bit.
            let mut bytes = setup.bytes.clone();
            bytes[at] = 9;
            setup.check(&bytes, &format!("{id}, byte {at} becomes 9"), false);
        }
    }
}

#[test]
fn a_folder_with_a_damaged_name_length_stays_on_the_home_page() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let title = "First year engineering mathematics, lectures and assignments";
    let outer = library.new_folder(title, None, None).unwrap();
    let inner = library.new_notebook("Healthy notebook", None, Some(outer), &[blank()]).unwrap();
    let inside = library.contents(Some(outer)).unwrap();
    drop(library);
    open_db(folder.path()).pragma_update(None, "journal_mode", "delete").unwrap();
    let file = folder.path().join("library.sqlite");
    let mut bytes = std::fs::read(&file).unwrap();
    let name = bytes.windows(title.len()).position(|part| part == title.as_bytes()).unwrap();
    // The length is 2 * 60 + 13, in two bytes. The first one loses the bit that says so.
    let length = (name - 30..name).find(|at| bytes[*at..*at + 2] == [0x81, 0x05]).unwrap();
    bytes[length] = 0x01;
    std::fs::write(&file, &bytes).unwrap();

    let library = Library::open(folder.path()).unwrap();
    assert_eq!(library.deleted().unwrap(), []);
    let home = library.contents(None).unwrap();
    assert_eq!((home.len(), home[0].id, home[0].deleted), (1, outer, None));
    assert!(home[0].damage.as_ref().unwrap().contains("deletion date"), "{:?}", home[0].damage);
    assert_eq!(library.contents(Some(outer)).unwrap(), inside);
    assert_eq!(inside[0].id, inner);
}

/// Each line of the index claims to be about each other page in turn.
#[test]
fn a_line_about_another_page_brings_no_deleted_page_back() {
    let setup = Setup::new();
    let block = setup.block("page_changed");
    let number = |at: usize| usize::from(setup.bytes[at]) << 8 | usize::from(setup.bytes[at + 1]);
    for cell in 0..number(block + 3) {
        let start = block + number(block + 8 + 2 * cell);
        // The number of the page is the last byte. Number 1 takes none.
        let last = start + usize::from(setup.bytes[start]);
        let own = setup.bytes[last];
        if setup.bytes[start + usize::from(setup.bytes[start + 1])] == 9 {
            continue;
        }
        for other in 2..=9 {
            let name = format!("the line of page {own} says {other}");
            let mut bytes = setup.bytes.clone();
            bytes[last] = other;
            setup.put(&bytes);
            let after = setup.lists(&name);
            let ids = |pages: &[PageListing]| {
                let mut ids = vec![];
                for page in pages {
                    ids.push(page.id);
                }
                ids
            };
            for (new, old) in [
                (&after.week_1, &setup.before.week_1),
                (&after.week_1_deleted, &setup.before.week_1_deleted),
                (&after.week_2, &setup.before.week_2),
                (&after.diary, &setup.before.diary),
            ] {
                assert_eq!(ids(new), ids(old), "{name}");
            }
        }
    }
}

/// Two lines that changed places leave no number missing.
#[test]
fn two_lines_that_changed_places_bring_no_deleted_page_back() {
    let setup = Setup::new();
    let block = setup.block("page_changed");
    let number = |at: usize| usize::from(setup.bytes[at]) << 8 | usize::from(setup.bytes[at + 1]);
    let mut bytes = setup.bytes.clone();
    for cell in 0..number(block + 3) {
        let start = block + number(block + 8 + 2 * cell);
        let last = start + usize::from(setup.bytes[start]);
        // Page 3 isn't deleted, and page 4 is.
        if setup.bytes[last] == 3 {
            bytes[last] = 4;
        } else if setup.bytes[last] == 4 {
            bytes[last] = 3;
        }
    }
    assert_ne!(bytes, setup.bytes);
    setup.put(&bytes);
    let after = setup.lists("changed places");
    assert_eq!((after.week_1.len(), after.week_1_deleted.len()), (3, 1));
    assert_eq!(after.week_1_deleted[0].id, setup.before.week_1_deleted[0].id);
}

/// What can't be right about a deletion. It's shown, because that is safer than hiding it.
#[test]
fn a_deletion_that_can_not_be_trusted_is_shown_with_a_mark() {
    let setup = Setup::new();
    for (change, is_shown) in [
        ("deleted = -deleted", true),
        ("deleted = 1", true),
        ("deleted = x'00'", true),
        // As if every column after the name had slipped by one.
        ("name = 1, color = 'nn', created = x'00'", true),
        ("parent = NULL, name = x'05', color = x'07'", true),
        // One other damaged column is no reason to doubt it.
        ("name = x'ff'", false),
        ("color = 'red'", false),
        ("id = x'00'", false),
    ] {
        setup.put(&setup.bytes);
        without_type_checks(setup.folder.path(), &format!("UPDATE shelf SET {change} WHERE num = 6"));
        let library = setup.library();
        let trash = library.deleted().unwrap();
        let home = library.contents(None).unwrap();
        assert_eq!((trash.len(), home.len()), if is_shown { (0, 4) } else { (1, 3) }, "{change}");
        let marks = trash.iter().chain(&home).filter(|listing| listing.damage.is_some()).count();
        assert_eq!(marks, 1, "{change}");
    }
}

/// If it's unclear which folder something is in, a deleted one can't hide it.
#[test]
fn a_notebook_in_an_unclear_folder_is_not_hidden_by_a_deleted_one() {
    let setup = Setup::new();
    let library = setup.library();
    let empty = setup.before.home.iter().find(|listing| listing.name == "Empty").unwrap().id;
    library.delete(&[empty]).unwrap();
    drop(library);
    without_type_checks(setup.folder.path(), "UPDATE shelf SET parent = 9 WHERE num = 3");
    setup.db().pragma_update(None, "journal_mode", "delete").unwrap();
    let file = setup.folder.path().join("library.sqlite");
    let mut bytes = std::fs::read(&file).unwrap();
    // The row now says 9, which doesn't exist. The index will say 2, which is deleted.
    let line = bytes.windows(6).position(|part| part == [5, 3, 1, 1, 9, 3]).unwrap();
    bytes[line + 4] = 2;
    setup.put(&bytes);
    let after = setup.lists("unclear folder");
    assert_eq!(after.home.len(), 3);
    let shown = after.home.iter().find(|listing| listing.id == setup.week_1).unwrap();
    assert!(shown.damage.as_ref().unwrap().contains("folder"));
    assert_eq!(after.week_1, setup.before.week_1);
}

/// Small, always the same numbers for the same seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

#[test]
fn random_damage_in_many_places_hides_nothing() {
    // More runs for a longer look, such as NIBLA_RUNS=20000.
    let runs = std::env::var("NIBLA_RUNS").ok().and_then(|runs| runs.parse().ok()).unwrap_or(300);
    std::thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || damage_at_random(seed, runs / 4));
        }
    });
}

fn damage_at_random(seed: u64, runs: usize) {
    let setup = LongNames::new(&long_names());
    let mut dice = Dice(seed * 7919);
    let mut parts = vec![];
    for name in SHELF_PARTS.iter().chain(&PAGE_PARTS) {
        parts.push((*name, setup.used_bytes(name)));
    }
    for run in 0..runs {
        let mut bytes = setup.bytes.clone();
        let mut name = format!("seed {seed}, run {run}");
        for _ in 0..1 + dice.roll(6) {
            let (part, spots) = &parts[dice.roll(parts.len())];
            let at = spots[dice.roll(spots.len())];
            if dice.roll(3) == 0 {
                bytes[at] = dice.roll(256) as u8;
            } else {
                bytes[at] ^= 1 << dice.roll(8);
            }
            name.push_str(&format!(", {part} {at} is {}", bytes[at]));
        }
        let may_lose_pages = name.contains("sqlite_autoindex_page_2") && name.contains("page_changed");
        setup.check(&bytes, &name, may_lose_pages);
    }
}
