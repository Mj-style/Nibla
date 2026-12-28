//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.

use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::page::{self, Change, Entry, List, Page, Place};
use crate::{Error, Result, Stroke};

/// "Nibl" in ASCII. It marks the file as ours.
const APPLICATION_ID: i64 = 0x4e69_626c;

/// Each entry upgrades a library by one version. Never edit an entry that has shipped.
const UPGRADES: [&str; 1] = ["
    CREATE TABLE page (
        num INTEGER PRIMARY KEY,
        id BLOB NOT NULL UNIQUE,
        version INTEGER NOT NULL,
        changed INTEGER NOT NULL,
        head TEXT NOT NULL
    ) STRICT;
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

/// Room left between neighbors, so an entry can go between two others without
/// moving them. 2^32 still allows two billion entries on a page.
const GAP: i64 = 1 << 32;

/// Changes to one page that are saved together or not at all.
#[derive(Debug)]
pub(crate) struct Edit {
    pub number: u64,
    pub page: Uuid,
    pub changes: Vec<Change>,
}

pub(crate) struct Store {
    db: Connection,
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

    pub fn add_page(&mut self, page: &Page) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if find_page(&tx, page.id()).is_ok() {
            return Err(Error::PageExists(page.id()));
        }
        // A newer page may not have this field. Its own copy is what counts.
        let changed = page::number(&page.head, "changed").unwrap_or(0);
        tx.execute(
            "INSERT INTO page (id, version, changed, head) VALUES (?1, ?2, ?3, ?4)",
            params![page.id(), page.version() as i64, changed as i64, page::write(&page.head)],
        )?;
        let num = tx.last_insert_rowid();
        for list in List::ALL {
            for (i, entry) in page.list(list).iter().enumerate() {
                insert(&tx, num, list, (i as i64 + 1) * GAP, entry)?;
            }
        }
        tx.commit()?;
        Ok(())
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
            let entries = lists.get_mut(list as usize).ok_or_else(|| Error::Damaged(format!("unknown list {list}")))?;
            entries.push(Entry::parse(&unpack(row.get_ref(1)?.as_blob().map_err(rusqlite::Error::from)?)?)?);
        }
        Ok(Page::from_store(id, version, head, lists))
    }

    pub fn page_ids(&self) -> Result<Vec<Uuid>> {
        let mut rows = self.db.prepare("SELECT id FROM page ORDER BY num")?;
        let ids = rows.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(ids)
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

    /// Makes the database refuse to grow, as if the device were full.
    #[cfg(test)]
    pub fn set_full(&self, full: bool) {
        let limit: i64 = if full { 1 } else { 1 << 30 };
        self.db.query_row(&format!("PRAGMA max_page_count = {limit}"), [], |_| Ok(())).unwrap();
    }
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
    // The device's clock may have been set back, but `changed` never goes back.
    db.prepare_cached("UPDATE page SET changed = max(changed, ?2) WHERE num = ?1")?
        .execute(params![page, page::now() as i64])?;
    Ok(())
}

fn apply_change(db: &Connection, page: i64, change: &Change) -> Result<()> {
    match change {
        Change::Add { list, entry, place } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a new entry needs an id".into()))?;
            check_stroke(entry)?;
            if place_of(db, page, *list, id)?.is_some() {
                return Err(Error::EntryExists(id));
            }
            check_id_is_free(db, page, *list, entry, id)?;
            let place = make_room(db, page, *list, *place)?;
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
                Some(json) => head.insert(field.clone(), page::checked(json)?),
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

/// Stops the app from saving ink that can't be drawn.
fn check_stroke(entry: &Entry) -> Result<()> {
    if entry.kind() == Some("stroke") { Stroke::from_entry(entry).map(|_| ()) } else { Ok(()) }
}

/// Looks for the id in the other lists. Nothing on a page shares an id, except a
/// typed line and the item that draws it.
fn check_id_is_free(db: &Connection, page: i64, list: List, entry: &Entry, id: Uuid) -> Result<()> {
    let page_id: Uuid = db.prepare_cached("SELECT id FROM page WHERE num = ?1")?.query_row([page], |row| row.get(0))?;
    if id == page_id {
        return Err(Error::EntryExists(id));
    }
    let mut find = db.prepare_cached("SELECT list, body FROM entry WHERE page = ?1 AND id = ?2 AND list <> ?3")?;
    let mut rows = find.query(params![page, id, list as i64])?;
    while let Some(row) = rows.next()? {
        let other_list: i64 = row.get(0)?;
        let other = Entry::parse(&unpack(&row.get::<_, Vec<u8>>(1)?)?)?;
        let pair = |item: &Entry, other: i64, wanted: List| item.kind() == Some("line") && other == wanted as i64;
        let drawn = match list {
            List::Items => pair(entry, other_list, List::Lines),
            List::Lines => pair(&other, other_list, List::Items),
            List::Hints => false,
        };
        if !drawn {
            return Err(Error::EntryExists(id));
        }
    }
    Ok(())
}

fn insert(db: &Connection, page: i64, list: List, place: i64, entry: &Entry) -> Result<()> {
    db.prepare_cached("INSERT INTO entry (page, list, place, id, body) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![page, list as i64, place, entry.id(), pack(entry.json())?])?;
    Ok(())
}

fn place_of(db: &Connection, page: i64, list: List, id: Uuid) -> Result<Option<i64>> {
    let mut find = db.prepare_cached("SELECT place FROM entry WHERE page = ?1 AND list = ?2 AND id = ?3")?;
    Ok(find.query_row(params![page, list as i64, id], |row| row.get(0)).optional()?)
}

/// Finds a free number for a new entry. Places are always above 0.
fn make_room(db: &Connection, page: i64, list: List, place: Place) -> Result<i64> {
    if let Some(free) = free_place(db, page, list, place)? {
        return Ok(free);
    }
    // No number is left in between, so space everything out again. The places go
    // negative first, because no two entries may share one at any moment.
    db.execute("UPDATE entry SET place = -place WHERE page = ?1 AND list = ?2", params![page, list as i64])?;
    let mut rows = db.prepare("SELECT rowid FROM entry WHERE page = ?1 AND list = ?2 ORDER BY place DESC")?;
    let rows: Vec<i64> =
        rows.query_map(params![page, list as i64], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    for (i, row) in rows.iter().enumerate() {
        db.prepare_cached("UPDATE entry SET place = ?2 WHERE rowid = ?1")?.execute([*row, (i as i64 + 1) * GAP])?;
    }
    free_place(db, page, list, place)?.ok_or_else(|| Error::Broken("the page is full".into()))
}

fn free_place(db: &Connection, page: i64, list: List, place: Place) -> Result<Option<i64>> {
    let before = match place {
        Place::Start => 0,
        Place::After(id) => place_of(db, page, list, id)?.ok_or(Error::NoSuchEntry(id))?,
        Place::End => db
            .prepare_cached("SELECT coalesce(max(place), 0) FROM entry WHERE page = ?1 AND list = ?2")?
            .query_row(params![page, list as i64], |row| row.get(0))?,
    };
    let after: Option<i64> = db
        .prepare_cached("SELECT min(place) FROM entry WHERE page = ?1 AND list = ?2 AND place > ?3")?
        .query_row(params![page, list as i64, before], |row| row.get(0))?;
    Ok(match after {
        Some(after) => Some(before + (after - before) / 2).filter(|middle| *middle > before),
        None => before.checked_add(GAP),
    })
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
