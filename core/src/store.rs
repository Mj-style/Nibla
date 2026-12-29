//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.

use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::order::{GAP, Order};
use crate::page::{self, Change, Entry, List, Page};
use crate::{Error, Result, Stroke};

/// "Nibl" in ASCII. It marks the file as ours.
const APPLICATION_ID: i64 = 0x4e69_626c;

/// Each entry upgrades a library by one version. Never edit an entry that has shipped.
const UPGRADES: [&str; 1] = ["
    CREATE TABLE shelf (
        num INTEGER PRIMARY KEY,
        id BLOB NOT NULL UNIQUE,
        kind INTEGER NOT NULL,
        name TEXT NOT NULL,
        color TEXT,
        parent INTEGER REFERENCES shelf (num),
        created INTEGER NOT NULL,
        changed INTEGER NOT NULL,
        deleted INTEGER
    ) STRICT;
    CREATE INDEX shelf_parent ON shelf (parent);
    CREATE TABLE page (
        num INTEGER PRIMARY KEY,
        id BLOB NOT NULL UNIQUE,
        notebook INTEGER NOT NULL REFERENCES shelf (num),
        place INTEGER NOT NULL,
        deleted INTEGER,
        version INTEGER NOT NULL,
        changed INTEGER NOT NULL,
        head TEXT NOT NULL,
        UNIQUE (notebook, place)
    ) STRICT;
    CREATE INDEX page_changed ON page (notebook, deleted, changed);
    CREATE TABLE entry (
        page INTEGER NOT NULL REFERENCES page (num),
        list INTEGER NOT NULL,
        place INTEGER NOT NULL,
        id BLOB,
        body BLOB NOT NULL,
        UNIQUE (page, list, place),
        UNIQUE (page, id, list)
    ) STRICT;
"];

/// Changes to one page that are saved together or not at all.
#[derive(Debug)]
pub(crate) struct Edit {
    pub number: u64,
    pub page: Uuid,
    pub changes: Vec<Change>,
    /// Set if this edit does nothing but replace one entry.
    pub replaces: Option<Replaced>,
    /// The answer of `is_sound`, once someone has asked.
    sound: OnceLock<bool>,
}

/// Which entry an edit replaces. If two of these are equal and both entries are sound,
/// the database accepts both edits or rejects both, as long as nothing comes in between.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub list: List,
    pub id: Uuid,
    /// The kind counts too, because only an item of the kind `line` may share its id.
    pub kind: Option<String>,
}

impl Edit {
    /// The queue fills in the number.
    pub fn new(page: Uuid, changes: Vec<Change>) -> Edit {
        let mut replaces = None;
        if let [Change::Replace { list, entry }] = changes.as_slice() {
            let kind = entry.kind().map(str::to_owned);
            replaces = entry.id().map(|id| Replaced { list: *list, id, kind });
        }
        Edit { number: 0, page, changes, replaces, sound: OnceLock::new() }
    }

    /// False if a stroke in this edit is broken. Slow for a long stroke the first time,
    /// so never call it while holding the queue.
    pub fn is_sound(&self) -> bool {
        let check = || {
            for change in &self.changes {
                let fine = match change {
                    Change::Add { entry, .. } | Change::Replace { entry, .. } => check_stroke(entry).is_ok(),
                    Change::Remove { .. } | Change::Set { .. } => true,
                };
                if !fine {
                    return false;
                }
            }
            true
        };
        // A bug that panics here must not lose the edit or end autosave.
        *self.sound.get_or_init(|| catch_unwind(AssertUnwindSafe(check)).unwrap_or(false))
    }

    /// True if saving only this edit is as good as saving `older` and then this one.
    /// It never checks a stroke itself: if nobody has asked `is_sound` yet, it says no.
    pub fn may_take_over(&self, older: &Edit) -> bool {
        self.page == older.page
            && self.replaces.is_some()
            && self.replaces == older.replaces
            && self.sound.get() == Some(&true)
            && older.sound.get() == Some(&true)
    }
}

pub(crate) struct Store {
    pub(crate) db: Connection,
    #[cfg(test)]
    pub panic_next: bool,
}

impl Store {
    pub fn open(folder: &Path) -> Result<Store> {
        std::fs::create_dir_all(folder)?;
        let file = folder.join("library.sqlite");
        let size = |path: &Path| std::fs::metadata(path).map_or(0, |file| file.len());
        // SQLite would throw the side file away here, and it may hold ink.
        if size(&file) == 0 && size(&folder.join("library.sqlite-wal")) > 0 {
            return Err(Error::Damaged("library.sqlite is missing, but library.sqlite-wal is still there".into()));
        }
        let mut db = Connection::open(&file)?;
        // Short, because autosave tries again by itself.
        db.busy_timeout(std::time::Duration::from_secs(1))?;

        let number = |db: &Connection, name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
        let tables: i64 = db.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
        if tables > 0 && number(&db, "application_id")? != APPLICATION_ID {
            return Err(Error::NotALibrary);
        }
        if number(&db, "user_version")? > UPGRADES.len() as i64 {
            return Err(Error::NewerLibrary);
        }

        // Lets a later version give the space of deleted notes back to the device.
        // It only works if it's set before anything is stored.
        db.pragma_update(None, "auto_vacuum", "incremental")?;
        // Write new data to a side file first, so a crash can't damage old data.
        db.pragma_update(None, "journal_mode", "wal")?;
        // Wait until the data is really on the disk, so losing power is safe too.
        // Apple devices only promise that with fullfsync.
        db.pragma_update(None, "synchronous", "full")?;
        db.pragma_update(None, "fullfsync", true)?;
        db.pragma_update(None, "checkpoint_fullfsync", true)?;
        db.pragma_update(None, "foreign_keys", true)?;

        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = number(&tx, "user_version")? as usize;
        for upgrade in UPGRADES.iter().skip(done) {
            tx.execute_batch(upgrade)?;
        }
        if done < UPGRADES.len() {
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", UPGRADES.len() as i64)?;
        }
        tx.commit()?;
        Ok(Store {
            db,
            #[cfg(test)]
            panic_next: false,
        })
    }

    pub fn page(&self, id: Uuid) -> Result<Page> {
        // One transaction, so the page can't change between the two reads.
        let tx = self.db.unchecked_transaction()?;
        let (num, version) = find_page(&tx, id)?;
        let (changed, head): (i64, String) =
            tx.query_row("SELECT changed, head FROM page WHERE num = ?1", [num], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut head = page::fields(&head)?;
        if version > page::VERSION {
            return Page::parse(&page::write(&head));
        }
        head.insert("changed".into(), changed.to_string());
        let mut lists = [vec![], vec![], vec![]];
        let mut rows = tx.prepare_cached("SELECT list, body FROM entry WHERE page = ?1 ORDER BY list, place")?;
        let mut rows = rows.query([num])?;
        while let Some(row) = rows.next()? {
            let list: i64 = row.get(0)?;
            let entries = lists.get_mut(list as usize).ok_or_else(|| unknown_list(list))?;
            entries.push(Entry::parse(&unpack(row.get_ref(1)?.as_blob().map_err(rusqlite::Error::from)?)?)?);
        }
        Ok(Page::from_store(id, version, head, lists))
    }

    /// Saves every edit, in order, and gives back those that made no sense.
    /// If the device fails, nothing is saved and all of them can be tried again.
    pub fn apply<'a>(&mut self, edits: impl Iterator<Item = &'a Edit>) -> Result<Vec<(usize, Error)>> {
        #[cfg(test)]
        if std::mem::take(&mut self.panic_next) {
            panic!("a test asked for this");
        }
        let mut rejected = vec![];
        let mut tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (i, edit) in edits.enumerate() {
            let entry = tx.savepoint()?;
            match apply_edit(&entry, edit) {
                Ok(()) => entry.commit()?,
                Err(error @ (Error::Storage(_) | Error::Full | Error::Busy)) => return Err(error),
                Err(error) => rejected.push((i, error)), // Dropping `entry` undoes this edit alone.
            }
        }
        tx.commit()?;
        Ok(rejected)
    }

    /// The page as it will be once these edits are saved. The disk isn't touched.
    ///
    /// The edits are made in a small database in memory, by the same code that saves them.
    /// So a page never shows something that the real save will do differently.
    pub fn preview(page: &Page, edits: &[Arc<Edit>]) -> Result<Page> {
        let db = Connection::open_in_memory()?;
        for upgrade in UPGRADES {
            db.execute_batch(upgrade)?;
        }
        // Every page needs a notebook, so make one up.
        db.execute("INSERT INTO shelf (id, kind, name, created, changed) VALUES (?1, 1, '', 0, 0)", [Uuid::new_v4()])?;
        insert_page(&db, db.last_insert_rowid(), GAP, page)?;
        let mut store = Store {
            db,
            #[cfg(test)]
            panic_next: false,
        };
        // The ones it refuses are left out here. The real save hands them back later.
        store.apply(edits.iter().map(|edit| &**edit))?;
        let mut preview = store.page(page.id())?;
        // Even if all were refused, because until then their ink is only in memory.
        preview.unsaved = !edits.is_empty();
        Ok(preview)
    }

    /// Makes the database refuse to grow, as if the device were full.
    #[cfg(test)]
    pub fn set_full(&self, full: bool) {
        let limit: i64 = if full { 1 } else { 1 << 30 };
        self.db.query_row(&format!("PRAGMA max_page_count = {limit}"), [], |_| Ok(())).unwrap();
    }
}

pub(crate) fn insert_page(db: &Connection, notebook: i64, place: i64, page: &Page) -> Result<()> {
    if find_page(db, page.id()).is_ok() {
        return Err(Error::PageExists(page.id()));
    }
    // A newer page may not have this field. Its own copy is what counts.
    let changed = page::number(&page.head, "changed").unwrap_or(0) as i64;
    db.prepare_cached(
        "INSERT INTO page (id, notebook, place, version, changed, head) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![page.id(), notebook, place, page.version() as i64, changed, page::write(&page.head)])?;
    let num = db.last_insert_rowid();
    for list in List::ALL {
        for (i, entry) in page.list(list).iter().enumerate() {
            insert(db, num, list, (i as i64 + 1) * GAP, entry)?;
        }
    }
    Ok(())
}

fn find_page(db: &Connection, id: Uuid) -> Result<(i64, u64)> {
    db.prepare_cached("SELECT num, version FROM page WHERE id = ?1")?
        .query_row([id], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))
        .optional()?
        .ok_or(Error::NoSuchPage(id))
}

fn apply_edit(db: &Connection, edit: &Edit) -> Result<()> {
    let (page, version) = find_page(db, edit.page)?;
    if version > page::VERSION {
        return Err(Error::NewerPage);
    }
    for change in &edit.changes {
        apply_change(db, page, change)?;
    }
    check_look(db, page, &edit.changes)?;
    // The device's clock may have been set back, but every edit must still raise
    // `changed`, because that is how the app knows a page's picture is out of date.
    // It stops at the largest number the format allows, which no real clock reaches.
    db.prepare_cached("UPDATE page SET changed = min(max(changed + 1, ?2), ?3) WHERE num = ?1")?.execute(params![
        page,
        page::now() as i64,
        page::LARGEST_NUMBER as i64
    ])?;
    Ok(())
}

fn apply_change(db: &Connection, page: i64, change: &Change) -> Result<()> {
    match change {
        Change::Add { list, entry, place } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a new entry needs an id".into()))?;
            check_stroke(entry)?;
            if Order::of_entries(db, page, *list).place_of(id)?.is_some() {
                return Err(Error::EntryExists(id));
            }
            check_id_is_free(db, page, *list, entry, id)?;
            let place = Order::of_entries(db, page, *list).make_room(*place, Error::NoSuchEntry)?;
            insert(db, page, *list, place, entry)
        }
        Change::Replace { list, entry } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a changed entry needs an id".into()))?;
            check_stroke(entry)?;
            check_id_is_free(db, page, *list, entry, id)?;
            let rows = db
                .prepare_cached("UPDATE entry SET body = ?4 WHERE page = ?1 AND list = ?2 AND id = ?3")?
                .execute(params![page, *list as i64, id, pack(entry.json())?])?;
            if rows == 1 { Ok(()) } else { Err(Error::NoSuchEntry(id)) }
        }
        Change::Remove { list, id } => {
            let rows = db
                .prepare_cached("DELETE FROM entry WHERE page = ?1 AND list = ?2 AND id = ?3")?
                .execute(params![page, *list as i64, id])?;
            if rows == 1 { Ok(()) } else { Err(Error::NoSuchEntry(*id)) }
        }
        Change::Set { field, json } => {
            if page::is_fixed(field) {
                return Err(Error::Broken(format!("{field} can't be set")));
            }
            let head: String = db.query_row("SELECT head FROM page WHERE num = ?1", [page], |row| row.get(0))?;
            let mut head = page::fields(&head)?;
            match json {
                Some(json) => {
                    if field == "size" {
                        page::check_size(json)?;
                    }
                    if field == "paper" {
                        page::check_paper(json)?;
                    }
                    head.insert(field.clone(), page::checked(json)?)
                }
                None if ["size", "paper"].contains(&field.as_str()) => {
                    return Err(Error::Broken(format!("a page needs its {field}")));
                }
                None => head.remove(field),
            };
            db.execute("UPDATE page SET head = ?2 WHERE num = ?1", params![page, page::write(&head)])?;
            Ok(())
        }
    }
}

/// After an edit that sets the size or paper, checks that the two still go together. Only
/// the end result counts, so one edit can turn a whiteboard into a page of a PDF.
fn check_look(db: &Connection, page: i64, changes: &[Change]) -> Result<()> {
    let sets_look =
        changes.iter().any(|change| matches!(change, Change::Set { field, .. } if field == "size" || field == "paper"));
    if !sets_look {
        return Ok(());
    }
    let head: String = db.query_row("SELECT head FROM page WHERE num = ?1", [page], |row| row.get(0))?;
    let head = page::fields(&head)?;
    match (head.get("size"), head.get("paper")) {
        (Some(size), Some(paper)) => page::check_fit(size, paper),
        _ => Ok(()),
    }
}

/// Stops the app from saving ink that can't be drawn.
fn check_stroke(entry: &Entry) -> Result<()> {
    if entry.kind() == Some("stroke") { Stroke::from_entry(entry).map(|_| ()) } else { Ok(()) }
}

/// Looks for the id in the other lists. `Page::parse` follows the same rule, so any
/// page that can be imported can also be changed.
fn check_id_is_free(db: &Connection, page: i64, list: List, entry: &Entry, id: Uuid) -> Result<()> {
    let page_id: Uuid = db.prepare_cached("SELECT id FROM page WHERE num = ?1")?.query_row([page], |row| row.get(0))?;
    if id == page_id {
        return Err(Error::EntryExists(id));
    }
    let mut find = db.prepare_cached("SELECT list, body FROM entry WHERE page = ?1 AND id = ?2 AND list <> ?3")?;
    let mut rows = find.query(params![page, id, list as i64])?;
    while let Some(row) = rows.next()? {
        let number: i64 = row.get(0)?;
        let other_list = List::ALL.get(number as usize).ok_or_else(|| unknown_list(number))?;
        let other = Entry::parse(&unpack(&row.get::<_, Vec<u8>>(1)?)?)?;
        if !page::may_share_id((list, entry), (*other_list, &other)) {
            return Err(Error::EntryExists(id));
        }
    }
    Ok(())
}

fn unknown_list(number: i64) -> Error {
    Error::Damaged(format!("unknown list {number}"))
}

fn insert(db: &Connection, page: i64, list: List, place: i64, entry: &Entry) -> Result<()> {
    db.prepare_cached("INSERT INTO entry (page, list, place, id, body) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![page, list as i64, place, entry.id(), pack(entry.json())?])?;
    Ok(())
}

/// Zlib rather than plain deflate, because it adds a checksum. Without one,
/// damaged ink could open as different ink.
fn pack(json: &str) -> Result<Vec<u8>> {
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(json.as_bytes())?;
    Ok(packed.finish()?)
}

fn unpack(packed: &[u8]) -> Result<String> {
    let mut json = String::new();
    let damaged = |error| Error::Damaged(format!("an entry can't be read: {error}"));
    ZlibDecoder::new(packed).read_to_string(&mut json).map_err(damaged)?;
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

    #[test]
    fn the_settings_that_keep_ink_safe_are_on() {
        let folder = tempfile::tempdir().unwrap();
        drop(Store::open(folder.path()).unwrap());
        let store = Store::open(folder.path()).unwrap();
        let number = |name| store.db.pragma_query_value(None, name, |row| row.get::<_, i64>(0)).unwrap();
        assert_eq!(number("synchronous"), 2, "full");
        assert_eq!(number("fullfsync"), 1);
        assert_eq!(number("checkpoint_fullfsync"), 1);
        assert_eq!(number("auto_vacuum"), 2, "incremental");
        let journal: String = store.db.pragma_query_value(None, "journal_mode", |row| row.get(0)).unwrap();
        assert_eq!(journal, "wal");
    }

    /// Before `Page::parse` refused shared ids, such a page could be stored.
    #[test]
    fn a_stored_page_whose_entries_share_an_id_still_opens() {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let mut page = Page::blank("null", PAPER).unwrap();
        let id = Uuid::new_v4();
        for list in List::ALL {
            page.lists[list as usize].push(Entry::parse(&format!(r#"{{"id":"{id}"}}"#)).unwrap());
        }
        library.new_notebook("Old", None, None, std::slice::from_ref(&page)).unwrap();
        drop(library);

        let library = Library::open(folder.path()).unwrap();
        assert_eq!(library.page(page.id()).unwrap(), page);
        // Taking the extra entries away puts the page right.
        for list in [List::Lines, List::Hints] {
            library.change(page.id(), vec![Change::Remove { list, id }]);
        }
        let entry = Entry::parse(&format!(r#"{{"id":"{id}","new":true}}"#)).unwrap();
        library.change(page.id(), vec![Change::Replace { list: List::Items, entry: entry.clone() }]);
        let mended = library.page(page.id()).unwrap();
        assert!(library.take_rejected().is_empty());
        assert_eq!(mended.list(List::Items), [entry]);
        Page::parse(&mended.to_json()).unwrap();
    }

    #[test]
    fn any_damage_to_saved_ink_is_noticed() {
        let json = r#"{"kind":"stroke","points":{"x":[9000,210,-10],"y":[10,-15,5],"t":[0,4,4]}}"#;
        let packed = pack(json).unwrap();
        for bit in 0..packed.len() * 8 {
            let mut damaged = packed.clone();
            damaged[bit / 8] ^= 1 << (bit % 8);
            if let Ok(read) = unpack(&damaged) {
                assert_eq!(read, json, "flipping bit {bit} changed the ink");
            }
        }
    }
}
