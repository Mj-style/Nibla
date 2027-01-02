//! Listing when SQLite says it is out of memory. It says that when the device is short of memory,
//! which passes, and also when damage makes an entry of an index look 2 GB long, which doesn't.
//!
//! This has a file of its own, because the limit on memory counts for the whole program.

use nibla_core::{Error, Library, Page};
use rusqlite::{Connection, ffi};

const BLOCK: usize = 4096;

/// Gives SQLite no more memory than it has now, until this is dropped.
struct Shortage;

impl Shortage {
    fn start() -> Shortage {
        // SAFETY: both calls only read or set a number inside SQLite.
        unsafe { ffi::sqlite3_hard_heap_limit64(ffi::sqlite3_memory_used().max(1)) };
        Shortage
    }
}

impl Drop for Shortage {
    fn drop(&mut self) {
        // SAFETY: as above. 0 means no limit.
        unsafe { ffi::sqlite3_hard_heap_limit64(0) };
    }
}

#[test]
fn an_impossible_length_is_damage_but_a_shortage_of_memory_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("library.sqlite");
    let library = Library::open(folder.path()).unwrap();
    let mut books = vec![];
    for name in ["A", "B", "C"] {
        let paper = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;
        let pages = [Page::blank("null", paper).unwrap(), Page::blank("null", paper).unwrap()];
        books.push(library.new_notebook(name, None, None, &pages).unwrap());
    }
    let home = library.contents(None).unwrap();
    let pages = library.pages(books[1]).unwrap();
    drop(library);
    let db = Connection::open(&file).unwrap();
    db.pragma_update(None, "journal_mode", "delete").unwrap();
    let mut roots = vec![];
    for index in [
        "sqlite_autoindex_shelf_1",
        "shelf_parent",
        "sqlite_autoindex_page_1",
        "sqlite_autoindex_page_2",
        "page_changed",
    ] {
        let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
        let root: u32 = db.query_row(sql, [index], |row| row.get(0)).unwrap();
        roots.push((index, root));
    }
    drop(db);
    let healthy = std::fs::read(&file).unwrap();

    let library = Library::open(folder.path()).unwrap();
    let shortage = Shortage::start();
    let listed = library.contents(None);
    drop(shortage);
    assert!(matches!(listed, Err(Error::Storage(_))), "{listed:?}");
    assert_eq!(library.contents(None).unwrap(), home);
    drop(library);

    for (index, root) in roots {
        let start = (root as usize - 1) * BLOCK;
        let mut bytes = healthy.clone();
        // The second entry now starts in the free room, where it says that it's 2^31 - 1 bytes long.
        bytes[start + 10..start + 12].copy_from_slice(&1000u16.to_be_bytes());
        bytes[start + 1000..start + 1005].copy_from_slice(&[0x87, 0xff, 0xff, 0xff, 0x7f]);
        for extra in ["library.sqlite-wal", "library.sqlite-shm"] {
            let _ = std::fs::remove_file(folder.path().join(extra));
        }
        std::fs::write(&file, &bytes).unwrap();

        let library = Library::open(folder.path()).unwrap();
        let listed = library.contents(None).expect(index);
        assert_eq!(listed.len(), 3, "{index}");
        for (new, old) in listed.iter().zip(&home) {
            assert_eq!((new.id, &new.name, new.pages), (old.id, &old.name, old.pages), "{index}");
        }
        let mut found = vec![];
        for page in library.pages(books[1]).expect(index) {
            found.push(page.id);
        }
        assert_eq!(found, [pages[0].id, pages[1].id], "{index}");

        // Short of memory as well, it can't be told what is damaged, so nothing is claimed.
        let shortage = Shortage::start();
        let listed = library.contents(None);
        drop(shortage);
        if let Ok(listed) = listed {
            assert_eq!(listed, library.contents(None).unwrap(), "{index}");
        }
    }
}
