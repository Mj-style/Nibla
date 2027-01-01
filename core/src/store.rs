//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.
//!
//! When the disk damages the file, one rule keeps ink safe: a page that is known to be damaged
//! is never written to. It opens with every entry that can be read, and every edit to it is
//! handed back. To know about damage in time, a page is read whole before the first edit to it,
//! unless it was opened already. Before a save counts, each page it wrote is checked again:
//! every entry must still be found, and those stored near the changed ones are read whole.
//!
//! When damage may be in one of SQLite's indexes, a note beside the database remembers the page.
//! The next time the library opens, it's copied into a new file from its rows alone, which makes
//! new indexes. The new file only takes the old one's place once all of it was checked, and the old
//! one is kept. See `rebuild`.
//!
//! This is what that can't do:
//!
//! - Nothing checks the whole file, because that would make the first save wait. So damage is
//!   only found on pages that are opened or changed.
//! - If the disk damages a page after it was read, a save only notices what its check meets.
//! - Pages share the blocks of the file, and SQLite trusts what a block says about its rows and
//!   its free room. If that is wrong, an edit to a healthy page can cost entries of another
//!   page, or stop that page from opening. Only the pages that were written are checked.
//!   Adding, moving and deleting pages can do the same.
//! - The page's own fields have no checksum, so a changed letter in them, such as in a color,
//!   isn't noticed.
//! - The shelf doesn't follow this rule. Moving, deleting or restoring a page changes that
//!   page's own row, even if the page is damaged. Adding or moving other pages can change its
//!   place in the notebook. None of these edits the page's entries.
//! - Damage that only a list of notebooks or pages meets leaves no note, so nothing is rebuilt
//!   until a page is damaged too.
//! - A library whose rows are damaged in a way that loses or moves some of them is never rebuilt,
//!   because the new file would make that look right. If a row and the index that could tell are
//!   both damaged, a rebuild can still miss that a stroke moved in front of another.
//! - A rebuild needs free room for a second library, and the old file keeps taking that room.
//!   Nothing deletes it yet.
//! - If the first block of the file is damaged, the library may not open at all. A page whose
//!   own row can't be found doesn't open, and may look as if it doesn't exist.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::order::{GAP, Order};
use crate::page::{self, Change, DamagedEntry, Entry, List, Page, Place};
use crate::{Error, Result, Stroke};

/// "Nibl" in ASCII. It marks the file as ours.
const APPLICATION_ID: i64 = 0x4e69_626c;

/// How many bytes of rows on each side of a changed one are read again. SQLite moves rows
/// between a block of 4096 bytes and the two beside it, so this is three blocks.
const NEAR: i64 = 3 * 4096;

/// The entries of a page, as the index on places has them.
const PLACES: &str =
    "SELECT rowid, list, place FROM entry INDEXED BY sqlite_autoindex_entry_1 WHERE page = ?1 ORDER BY list, place";

/// The entries of a page, as the index on ids has them.
const IDS: &str = "SELECT rowid, list, id FROM entry INDEXED BY sqlite_autoindex_entry_2 WHERE page = ?1";

/// The library itself, in its folder.
const LIBRARY: &str = "library.sqlite";

/// The file that remembers damaged pages until the library opens again. It isn't in the database,
/// because nothing may be written to a damaged page's blocks.
const NOTE: &str = "library.damage";

/// What the name of an unfinished rebuilt library starts with.
const UNFINISHED: &str = "library.rebuild-";

/// How often a rebuild is started for the same page. If the app is killed each time, it must still
/// open some day.
const TRIES: u32 = 3;

/// More wrong lines than this in the indexes of one table, and a rebuild is given up.
const MOST_ODD_LINES: usize = 100_000;

/// The tables, and their columns.
const TABLES: [(&str, &str); 3] = [
    ("shelf", "num, id, kind, name, color, parent, created, changed, deleted"),
    ("page", "num, id, notebook, place, deleted, version, changed, head"),
    ("entry", "rowid, page, list, place, id, body"),
];

/// The indexes of each table, and their columns in order.
const INDEXES: [(&str, &[Index]); 3] = [
    (
        "shelf",
        &[
            Index { name: "sqlite_autoindex_shelf_1", columns: &["id"] },
            Index { name: "shelf_parent", columns: &["parent"] },
        ],
    ),
    (
        "page",
        &[
            Index { name: "sqlite_autoindex_page_1", columns: &["id"] },
            Index { name: "sqlite_autoindex_page_2", columns: &["notebook", "place"] },
            Index { name: "page_changed", columns: &["notebook", "deleted", "changed"] },
        ],
    ),
    (
        "entry",
        &[
            Index { name: "sqlite_autoindex_entry_1", columns: &["page", "list", "place"] },
            Index { name: "sqlite_autoindex_entry_2", columns: &["page", "id", "list"] },
        ],
    ),
];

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
    /// The answer of `is_sound`, once someone has asked.
    sound: OnceLock<bool>,
}

impl Edit {
    /// The queue fills in the number.
    pub fn new(page: Uuid, changes: Vec<Change>) -> Edit {
        Edit { number: 0, page, changes, sound: OnceLock::new() }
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
}

/// What stopped a save, with the page that was being saved, if that is clear.
type Failure = (Option<Uuid>, Error);

pub(crate) struct Store {
    pub(crate) db: Connection,
    /// The pages that were read since the library opened. If a page is damaged, it says how,
    /// and then the page is never written to.
    checked: HashMap<Uuid, Option<String>>,
    #[cfg(test)]
    pub panic_next: bool,
    /// Pages that the device refuses to write to.
    #[cfg(test)]
    pub stuck: HashSet<Uuid>,
}

impl Store {
    pub fn open(folder: &Path) -> Result<Store> {
        std::fs::create_dir_all(folder)?;
        let file = folder.join(LIBRARY);
        let size = |path: &Path| std::fs::metadata(path).map_or(0, |file| file.len());
        // SQLite would throw the side file away here, and it may hold ink.
        if size(&file) == 0 && size(&folder.join("library.sqlite-wal")) > 0 {
            return Err(Error::Damaged("library.sqlite is missing, but library.sqlite-wal is still there".into()));
        }
        // A healthy library has no note, so this only looks for one.
        let noted = rebuild_if_noted(folder);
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
        wait_for_the_disk(&db)?;
        db.pragma_update(None, "foreign_keys", true)?;
        // Every save looks up all entries of its page. The usual 2 MB is too little for a full one.
        db.pragma_update(None, "cache_size", -8000)?;
        // Room for every query that a save uses, so that none has to be prepared twice.
        db.set_prepared_statement_cache_capacity(64);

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
        if !noted.is_empty() {
            settle_note(&db, folder, noted);
        }
        Ok(Store {
            db,
            checked: HashMap::new(),
            #[cfg(test)]
            panic_next: false,
            #[cfg(test)]
            stuck: HashSet::new(),
        })
    }

    /// Reads a page. If something in it is damaged, the rest still opens, and from then on the
    /// page can't be changed.
    pub fn page(&mut self, id: Uuid) -> Result<Page> {
        // One transaction, so the page can't change between two reads.
        let tx = self.db.unchecked_transaction()?;
        let read = read_page(&tx, id);
        drop(tx);
        if may_be_an_index(&read) {
            self.leave_note(id);
        }
        let mut read = read.map(|(page, _)| page);
        match &mut read {
            Ok(page) => match &page.damage {
                Some(why) => self.mark_damaged(id, why.clone()),
                // Saving may have met damage that doesn't show here.
                None => page.damage = self.checked.entry(id).or_default().clone(),
            },
            Err(Error::Damaged(why)) => self.mark_damaged(id, why.clone()),
            Err(_) => {}
        }
        read
    }

    /// Remembers a page with damage that a rebuild may mend, for the next time the library opens.
    /// If this fails, the page is still known to be damaged, and the note is left another time.
    fn leave_note(&self, page: Uuid) {
        // The small databases in memory have no folder.
        let Some(folder) = self.db.path().filter(|path| !path.is_empty()).and_then(|path| Path::new(path).parent())
        else {
            return;
        };
        let mut noted = read_note(folder);
        if noted.iter().all(|(id, _)| *id != page) {
            noted.push((page, 0));
            let _ = write_note(folder, &noted);
        }
    }

    /// Why a page can't be written to, if it is known to be damaged.
    fn damage(&self, page: Uuid) -> Option<&str> {
        self.checked.get(&page)?.as_deref()
    }

    /// The first reason stays, because damage found later often follows from it.
    fn mark_damaged(&mut self, page: Uuid, why: String) {
        self.checked.entry(page).or_default().get_or_insert(why);
    }

    /// Reads a page that wasn't opened yet before the first edit to it, to find out if it's
    /// damaged. This only fails if the device does.
    fn check(&mut self, page: Uuid) -> Result<()> {
        if self.checked.contains_key(&page) {
            return Ok(());
        }
        match self.page(page) {
            // The edits to it are refused later, one by one.
            Ok(_) | Err(Error::Damaged(_) | Error::NoSuchPage(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Saves every edit, in order, and gives back those that made no sense, and all those to
    /// damaged pages. If the device fails, nothing is saved and all of them can be tried again.
    ///
    /// If damage gets in the way of a group of edits to several pages, it can be unclear which
    /// page it belongs to. That is an error too. Sent one by one, each edit is then saved or
    /// given back, so none has to wait for the damage to go away.
    pub fn apply<'a>(&mut self, edits: impl Iterator<Item = &'a Edit> + Clone) -> Result<Vec<(usize, Error)>> {
        #[cfg(test)]
        if std::mem::take(&mut self.panic_next) {
            panic!("a test asked for this");
        }
        // Not in the transaction below: once SQLite meets damage in one, it can refuse to
        // write anything else there, and that would stop the healthy pages.
        for edit in edits.clone() {
            self.check(edit.page)?;
        }
        // Each round marks one more page as damaged, so this ends.
        loop {
            match self.try_to_apply(edits.clone()) {
                Ok(rejected) => return Ok(rejected),
                Err((Some(page), Error::Damaged(why))) => {
                    self.leave_note(page);
                    self.mark_damaged(page, why);
                }
                Err((_, error)) => return Err(error),
            }
        }
    }

    /// One round of `apply`. It refuses all edits to pages that are marked as damaged.
    fn try_to_apply<'a>(
        &mut self,
        edits: impl Iterator<Item = &'a Edit>,
    ) -> std::result::Result<Vec<(usize, Error)>, Failure> {
        let mut rejected = vec![];
        let mut writable = vec![];
        // The rows that were written or removed on each page.
        let mut touched: HashMap<Uuid, HashSet<i64>> = HashMap::new();
        for (i, edit) in edits.enumerate() {
            match self.damage(edit.page) {
                Some(why) => rejected.push((i, Error::Damaged(why.to_owned()))),
                None => {
                    writable.push((i, edit));
                    touched.entry(edit.page).or_default();
                }
            }
        }
        if writable.is_empty() {
            return Ok(rejected);
        }
        let only_page = if touched.len() == 1 { Some(writable[0].1.page) } else { None };
        let unclear = |error: rusqlite::Error| (only_page, error.into());

        let mut tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(unclear)?;
        for (i, edit) in writable {
            let entry = tx.savepoint().map_err(unclear)?;
            #[cfg(test)]
            if self.stuck.contains(&edit.page) {
                return Err((Some(edit.page), Error::Storage("a test asked for this".into())));
            }
            match apply_edit(&entry, edit) {
                Ok(rows) => {
                    entry.commit().map_err(unclear)?;
                    touched.entry(edit.page).or_default().extend(rows);
                }
                Err(error @ (Error::Storage(_) | Error::Full | Error::Busy | Error::Damaged(_))) => {
                    return Err((Some(edit.page), error));
                }
                Err(error) => rejected.push((i, error)), // Dropping `entry` undoes this edit alone.
            }
        }
        // SQLite trusts what a block says about its free room. If that is wrong, it may have
        // written over other entries, so look before this counts.
        for (page, rows) in touched {
            match check_saved(&tx, page, &rows) {
                Ok(()) | Err(Error::NoSuchPage(_)) => {}
                Err(error) => return Err((Some(page), error)),
            }
        }
        tx.commit().map_err(unclear)?;
        Ok(rejected)
    }

    /// The page as it will be once these edits are saved. The disk isn't touched.
    ///
    /// The edits are made in a small database in memory, by the same code that saves them.
    /// So a page never shows something that the real save will do differently, unless the save
    /// meets damage. The page itself must not be damaged, because nothing can be saved to it.
    pub fn preview(page: &Page, edits: &[Arc<Edit>]) -> Result<Page> {
        let db = Connection::open_in_memory()?;
        for upgrade in UPGRADES {
            db.execute_batch(upgrade)?;
        }
        // Every page needs a notebook, so make one up.
        db.execute("INSERT INTO shelf (id, kind, name, created, changed) VALUES (?1, 1, '', 0, 0)", [Uuid::new_v4()])?;
        write_page(&db, db.last_insert_rowid(), GAP, page)?;
        let mut store = Store {
            db,
            // It was only just written, so there is no need to read it once more.
            checked: HashMap::from([(page.id(), None)]),
            #[cfg(test)]
            panic_next: false,
            #[cfg(test)]
            stuck: HashSet::new(),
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

/// Stores a new page and reads it back. If it isn't all there, that is an error, and nothing
/// may be committed.
pub(crate) fn insert_page(db: &Connection, notebook: i64, place: i64, page: &Page) -> Result<()> {
    write_page(db, notebook, place, page)?;
    let (stored, _) = read_page(db, page.id())?;
    // The stored date may be spelled another way, such as 140 for 1.4e2.
    let has_field = |(name, json): (&String, &String)| name == "changed" || stored.head.get(name) == Some(json);
    if stored.damage.is_none() && stored.lists == page.lists && page.head.iter().all(has_field) {
        Ok(())
    } else {
        Err(Error::Damaged(stored.damage.unwrap_or("a new page can't be read back".into())))
    }
}

/// A damaged page is refused, because the copy would look complete without the entries that
/// can't be read.
fn write_page(db: &Connection, notebook: i64, place: i64, page: &Page) -> Result<()> {
    if let Some(why) = &page.damage {
        return Err(Error::Damaged(why.clone()));
    }
    if find_page_number(db, page.id())?.is_some() {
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

/// Reads a page and checks all of it: every entry, whether both indexes agree with the
/// entries, and the page's own row. What can't be read or doesn't agree goes in `damage`.
///
/// It also gives back true if the damage may be in an index, and not only in an entry.
fn read_page(db: &Connection, id: Uuid) -> Result<(Page, bool)> {
    let row = read_page_row(db, id)?;
    let text =
        std::str::from_utf8(&row.head).map_err(|error| Error::Damaged(format!("the page's own fields: {error}")));
    if row.version > page::VERSION {
        // Newer pages are stored whole, so if one is damaged there is nothing left to show.
        let mut page = page::stored_newer_page(text?, id, row.version)?;
        let may_be_an_index = row.damage.is_some();
        page.damage = row.damage;
        return Ok((page, may_be_an_index));
    }
    let mut may_be_an_index = row.damage.is_some();
    let mut damage = row.damage;
    let mut damaged_head = None;
    let mut head = match text.and_then(|text| page::stored_head(text, id, row.version)) {
        Ok(head) => head,
        Err(error) => {
            damaged_head = Some(reason(error));
            page::stand_in_head(id, row.changed.unwrap_or(0))?
        }
    };
    // If the date can't be read, the one from when the page was made has to do.
    let changed = match row.changed {
        Some(changed) => changed,
        None => page::number(&head, "changed")?,
    };
    head.insert("changed".into(), changed.to_string());

    let (listed, disagreement) = list_entries(db, row.num)?;
    may_be_an_index = may_be_an_index || disagreement.is_some();
    let mut lists = [vec![], vec![], vec![]];
    let mut damaged = vec![];
    for Listed { list, id, entry } in listed {
        let known_list = usize::try_from(list).ok().and_then(|list| List::ALL.get(list).copied());
        let why = match (known_list, entry) {
            (Some(list), Ok(entry)) => {
                lists[list as usize].push(entry);
                continue;
            }
            (None, _) => format!("there is no list {list}"),
            (Some(_), Err(error)) => reason(error),
        };
        damaged.push(DamagedEntry { list: known_list, id, why });
    }
    damage = damage.or(damaged_head.clone()).or(damaged.first().map(|entry| entry.why.clone())).or(disagreement);
    let mut page = Page::from_store(id, row.version, head, lists);
    page.damage = damage;
    page.damaged = damaged;
    page.damaged_head = damaged_head;
    Ok((page, may_be_an_index))
}

/// True if a rebuild may mend what was wrong with a page.
fn may_be_an_index(read: &Result<(Page, bool)>) -> bool {
    match read {
        Ok((_, may_be_an_index)) => *may_be_an_index,
        Err(error) => matches!(error, Error::Damaged(_)),
    }
}

/// The text of an error, without "something saved is damaged" in front.
fn reason(error: Error) -> String {
    match error {
        Error::Damaged(why) => why,
        other => other.to_string(),
    }
}

/// Splits damage from a device that can't read right now, which may work again later.
fn or_damage<T>(read: Result<T>) -> Result<std::result::Result<T, String>> {
    match read {
        Ok(value) => Ok(Ok(value)),
        Err(Error::Damaged(why)) => Ok(Err(why)),
        Err(error) => Err(error),
    }
}

fn find_page_number(db: &Connection, id: Uuid) -> Result<Option<i64>> {
    // The index on ids has the number too, so damage to the rest of the row doesn't matter.
    Ok(db.prepare_cached("SELECT num FROM page WHERE id = ?1")?.query_row([id], |row| row.get(0)).optional()?)
}

/// A page's own row, as far as it can be read.
#[derive(Default)]
struct PageRow {
    num: i64,
    version: u64,
    changed: Option<u64>,
    head: Vec<u8>,
    damage: Option<String>,
}

fn read_page_row(db: &Connection, id: Uuid) -> Result<PageRow> {
    let known = or_damage(find_page_number(db, id))?.ok().flatten();
    // Looks at the pages themselves, in case the index on ids is damaged.
    let is_there = |num| db.prepare_cached("SELECT 1 FROM page WHERE num = ?1 AND id = ?2")?.exists(params![num, id]);
    let is_known = match known {
        Some(num) => or_damage(is_there(num).map_err(Error::from))? == Ok(true),
        None => false,
    };
    let mut found = None;
    if !is_known {
        let sql = "SELECT num FROM page NOT INDEXED WHERE id = ?1";
        let read = db.prepare_cached(sql)?.query_row([id], |row| row.get(0)).optional();
        found = or_damage(read.map_err(Error::from))?.ok().flatten();
    }
    let is_index_damaged = found.is_some();
    let num: i64 = match found.or(known) {
        Some(num) => num,
        None => return Err(find_page_number(db, id).err().unwrap_or(Error::NoSuchPage(id))),
    };
    let wrong_page = || Error::Damaged("the index leads to the wrong page".into());
    let read = db
        .prepare_cached("SELECT id, version, changed, head, notebook, place, deleted FROM page WHERE num = ?1")?
        .query_row([num], |row| {
            let number = |i| row.get_ref(i).map(|value| value.as_i64().ok());
            let has_id = row.get_ref(0)?.as_blob().ok() == Some(id.as_bytes().as_slice());
            let head = row.get_ref(3)?;
            let is_deleted_fine = matches!(row.get_ref(6)?, ValueRef::Null | ValueRef::Integer(_));
            let is_fine = has_id && matches!(head, ValueRef::Text(_)) && is_deleted_fine;
            let keys = [number(4)?, number(5)?, number(6)?];
            Ok((has_id, number(1)?, number(2)?, bytes_of(head).to_vec(), keys, is_fine))
        })
        .optional()
        .map_err(Error::from);
    let (has_id, version, changed, head, [notebook, place, deleted], is_fine) = match or_damage(read)? {
        Ok(read) => read.ok_or_else(wrong_page)?,
        // The entries may be fine, so the page opens without its own fields.
        Err(why) => return Ok(PageRow { num, version: page::VERSION, damage: Some(why), ..PageRow::default() }),
    };
    let fields = std::str::from_utf8(&head).ok().and_then(|text| page::fields(text).ok()).unwrap_or_default();
    // Either the index is damaged or the id in the row. The page's own fields say it too.
    if !has_id && fields.get("id") != Some(&format!("\"{id}\"")) {
        return Err(wrong_page());
    }

    let mut version = version.and_then(|version| u64::try_from(version).ok()).unwrap_or(0);
    let changed = changed.and_then(|changed| u64::try_from(changed).ok()).filter(|date| *date <= page::LARGEST_NUMBER);
    let mut is_fine = is_fine && !is_index_damaged && version > 0 && changed.is_some();
    if version == 0 {
        version = page::number(&fields, "version").unwrap_or(0).max(page::VERSION);
    }
    if version > page::VERSION {
        // Newer pages are stored whole. If this one has rows, its version is damaged.
        let mut has_rows = db.prepare_cached("SELECT 1 FROM entry WHERE page = ?1")?;
        if has_rows.exists([num])? {
            version = page::VERSION;
            is_fine = false;
        }
    }
    if is_fine {
        // Saving an edit changes the date in the first of these indexes.
        for sql in [
            "SELECT 1 FROM page INDEXED BY page_changed
             WHERE num = ?1 AND notebook = ?2 AND deleted IS ?4 AND changed = ?5 AND ?3 = ?3",
            "SELECT 1 FROM page INDEXED BY sqlite_autoindex_page_2
             WHERE num = ?1 AND notebook = ?2 AND place = ?3 AND ?4 IS ?4 AND ?5 = ?5",
        ] {
            let keys = params![num, notebook, place, deleted, changed.map(|date| date as i64)];
            let found = db.prepare_cached(sql)?.exists(keys).map_err(Error::from);
            is_fine = is_fine && or_damage(found)? == Ok(true);
        }
    }
    let damage = if is_fine { None } else { Some("the page's own row is damaged".into()) };
    Ok(PageRow { num, version, changed, head, damage })
}

/// The bytes of a value. Damage can turn bytes into text, and the checksum in an entry tells
/// whether they are all right. Numbers have none.
fn bytes_of(value: ValueRef<'_>) -> &[u8] {
    match value {
        ValueRef::Blob(bytes) | ValueRef::Text(bytes) => bytes,
        _ => &[],
    }
}

/// An entry of a page, or what is left of it.
struct Listed {
    /// Damage can turn the number of a list into something else. No list has the number -1.
    list: i64,
    id: Option<Uuid>,
    /// Always `Error::Damaged` if it can't be read.
    entry: Result<Entry>,
}

/// One line of an index: a row's number, its list, and its place or its id.
struct Line {
    row: i64,
    list: i64,
    key: Value,
}

/// Lists the entries of a page in order. Two indexes know them. Damage to one can hide an entry
/// or all that come after it, so entries that only the other one knows go at the end. If both
/// are damaged, the table itself is searched too, which is slow in a big library.
///
/// It also says so if the indexes and the rows don't agree on everything. Then the entries may
/// be fine, but writing could lose some of them.
fn list_entries(db: &Connection, page: i64) -> Result<(Vec<Listed>, Option<String>)> {
    let (mut first, first_damage) = read_index(db, page, PLACES)?;
    let (second, second_damage) = read_index(db, page, IDS)?;
    let place_of = |line: &Line| if let Value::Integer(place) = line.key { place } else { 0 };
    let place_key = |line: &Line| (line.list, place_of(line));
    // SQLite finds things by halving, so it only finds all of them if they're in order.
    let is_first_fine =
        first_damage.is_none() && first.windows(2).all(|pair| place_key(&pair[0]) < place_key(&pair[1]));
    let is_second_fine = second_damage.is_none() && second.windows(2).all(|pair| are_in_order(&pair[0], &pair[1]));
    let mut agrees = is_first_fine && is_second_fine && first.len() == second.len();
    let mut rest = vec![];
    if !is_first_fine && !is_second_fine {
        let (mut rows, _) = read_index(db, page, "SELECT rowid, list, place FROM entry NOT INDEXED WHERE page = ?1")?;
        rows.sort_by_key(place_key);
        rest = std::mem::replace(&mut first, rows);
    }

    let mut by_row: HashMap<i64, &Line> = HashMap::new();
    for line in &second {
        by_row.insert(line.row, line);
    }
    let mut seen = HashSet::new();
    let mut listed = vec![];
    let mut find = db.prepare_cached("SELECT page, list, place, id, body FROM entry WHERE rowid = ?1")?;
    let others = rest.iter().chain(&second).map(|line| (line, false));
    let lines = first.iter().map(|line| (line, true)).chain(others);
    for (line, is_first) in lines {
        let other = by_row.get(&line.row);
        let id_of = |value: &Value| if let Value::Blob(id) = value { Uuid::from_slice(id).ok() } else { None };
        let mut id = other.and_then(|other| id_of(&other.key));
        if !seen.insert(line.row) {
            if is_first {
                // The entry that belongs here can't be found any more.
                let entry = Err(Error::Damaged("the index lists another entry in its place".into()));
                listed.push(Listed { list: line.list, id: None, entry });
                agrees = false;
            }
            continue;
        }
        let mut list = line.list;
        let read = find.query_row([line.row], |row| {
            let number = |i| row.get_ref(i).map(|value| value.as_i64().ok());
            let id = row.get_ref(3)?;
            let body = row.get_ref(4)?;
            // The indexes and the row have to say the same about all of these.
            let mut is_same = number(0)? == Some(page) && number(1)? == Some(line.list);
            is_same = is_same && number(2)? == Some(place_of(line)) && place_of(line) > 0;
            is_same = is_same && other.is_some_and(|other| other.list == line.list && ValueRef::from(&other.key) == id);
            is_same = is_same && matches!(body, ValueRef::Blob(_));
            // An id is only good as bytes, because no edit could find it as anything else.
            let id = id.as_blob().ok();
            let entry = read_entry(id, bytes_of(body));
            Ok((number(0)? == Some(page), number(1)?, id.map(Uuid::from_slice), entry, is_same))
        });
        // Either the row vanished, or the index has a wrong number.
        agrees = agrees && !matches!(read, Err(rusqlite::Error::QueryReturnedNoRows));
        let entry = match or_damage(read.map_err(Error::from))? {
            Err(why) => Err(Error::Damaged(why)),
            Ok((is_on_page, stored_list, stored_id, entry, is_same)) => {
                agrees = agrees && is_same;
                if !is_on_page && (!is_first || other.is_none()) {
                    if !is_first {
                        continue;
                    }
                    Err(Error::Damaged("the index leads to an entry of another page".into()))
                } else {
                    id = stored_id.and_then(|id| id.ok());
                    // Where the two indexes differ, the row itself decides.
                    if let Some(other) = other
                        && stored_list == Some(other.list)
                    {
                        list = other.list;
                    }
                    entry
                }
            }
        };
        listed.push(Listed { list, id, entry });
    }
    let damage = if agrees { None } else { Some("the page's entries and their indexes don't agree".into()) };
    Ok((listed, damage))
}

/// The order of the index on ids. Entries without an id come first, and only those may be equal.
fn are_in_order(one: &Line, other: &Line) -> bool {
    let key = |line: &Line| (bytes_of(ValueRef::from(&line.key)).to_vec(), line.list);
    key(one) < key(other) || (one.key == Value::Null && other.key == Value::Null)
}

/// Checks a page after a save, before the save counts. `touched` holds the rows that it wrote or
/// removed.
///
/// This reads the page's own row and all of the page in both indexes, and finds every entry in
/// the table. Only the entries stored near the touched ones are read whole, because reading all
/// of them again would make saving to a full page slow.
fn check_saved(db: &Connection, id: Uuid, touched: &HashSet<i64>) -> Result<()> {
    let row = read_page_row(db, id)?;
    if let Some(why) = row.damage {
        return Err(Error::Damaged(why));
    }
    if row.version > page::VERSION {
        return Ok(()); // It has no entries, and every edit to it was refused.
    }
    let text =
        std::str::from_utf8(&row.head).map_err(|error| Error::Damaged(format!("the page's own fields: {error}")))?;
    page::stored_head(text, id, row.version)?;

    let disagree = || Error::Damaged("the page's entries and their indexes don't agree".into());
    let mut places: Vec<(i64, i64, i64)> = vec![];
    let mut find = db.prepare_cached(PLACES)?;
    let mut rows = find.query([row.num])?;
    while let Some(line) = rows.next()? {
        let (row, list, place) = (line.get(0)?, line.get(1)?, line.get(2)?);
        if places.last().is_some_and(|(_, last_list, last_place)| (*last_list, *last_place) >= (list, place)) {
            return Err(disagree());
        }
        places.push((row, list, place));
    }
    let mut ids: Vec<(i64, i64, Option<Uuid>)> = vec![];
    // This looks up every row in the table too. One wrong number in a block above the others can
    // hide rows that are far from the ones that were written.
    let mut find = db.prepare_cached(
        "SELECT i.rowid, i.list, i.id FROM entry i INDEXED BY sqlite_autoindex_entry_2
         CROSS JOIN entry t NOT INDEXED ON t.rowid = i.rowid
         WHERE i.page = ?1 AND t.page = i.page AND t.list = i.list AND t.id IS i.id",
    )?;
    let mut rows = find.query([row.num])?;
    while let Some(line) = rows.next()? {
        let (row, list, id) = (line.get(0)?, line.get(1)?, line.get(2)?);
        // Only entries without an id may be equal.
        if ids.last().is_some_and(|(_, last_list, last_id)| last_id.is_some() && (*last_id, *last_list) >= (id, list)) {
            return Err(disagree());
        }
        ids.push((row, list, id));
    }
    // Both indexes must know the same rows, each of them once, and the table must have them.
    places.sort_unstable();
    ids.sort_unstable();
    if places.len() != ids.len() {
        return Err(disagree());
    }
    for (one, other) in places.iter().zip(&ids) {
        if (one.0, one.1) != (other.0, other.1) {
            return Err(disagree());
        }
    }

    let mut find = db.prepare_cached(
        "SELECT rowid, list, place, id, body FROM entry NOT INDEXED WHERE rowid BETWEEN ?1 AND ?2 AND page = ?3",
    )?;
    for (first, last) in stretches_near(db, touched)? {
        // The table must have exactly the rows that the indexes lead to.
        let start = places.partition_point(|line| line.0 < first);
        let end = places.partition_point(|line| line.0 <= last);
        // Damaged row numbers can put the end before the start.
        let (Some(places), Some(ids)) = (places.get(start..end), ids.get(start..end)) else {
            return Err(disagree());
        };
        let mut known = places.iter().zip(ids);
        let mut rows = find.query([first, last, row.num])?;
        while let Some(stored) = rows.next()? {
            let (place, id) = known.next().ok_or_else(disagree)?;
            if (stored.get(0)?, stored.get(1)?, stored.get(2)?) != *place || stored.get::<_, Option<Uuid>>(3)? != id.2 {
                return Err(disagree());
            }
            check_entry(id.2, stored.get_ref(4)?.as_blob().map_err(rusqlite::Error::from)?)?;
        }
        if known.next().is_some() {
            return Err(disagree());
        }
    }
    Ok(())
}

/// The first and last row of each part of the table that a save may have rearranged, in order.
fn stretches_near(db: &Connection, touched: &HashSet<i64>) -> Result<Vec<(i64, i64)>> {
    let mut touched: Vec<i64> = touched.iter().copied().collect();
    touched.sort_unstable();
    let mut before = db.prepare_cached(
        "SELECT rowid, octet_length(body) FROM entry NOT INDEXED WHERE rowid < ?1 ORDER BY rowid DESC",
    )?;
    let mut after =
        db.prepare_cached("SELECT rowid, octet_length(body) FROM entry NOT INDEXED WHERE rowid > ?1 ORDER BY rowid")?;
    let mut stretches: Vec<(i64, i64)> = vec![];
    for (i, &row) in touched.iter().enumerate() {
        if stretches.last().is_none_or(|(_, last)| *last < row) {
            // Where the table ends, the indexes may still know a row that it has lost.
            stretches.push((last_row_near(&mut before, row)?.unwrap_or(i64::MIN), row));
        }
        let last = match touched.get(i + 1) {
            // Many rows close together, such as after erasing a lot, are looked up in one go.
            Some(&next) if next.saturating_sub(row) <= 16 => next,
            _ => last_row_near(&mut after, row)?.unwrap_or(i64::MAX),
        };
        if let Some(stretch) = stretches.last_mut() {
            stretch.1 = last.max(stretch.1);
        }
    }
    // Two of them may overlap a little. Then a few rows are read twice, which does no harm.
    Ok(stretches)
}

/// Goes from one row in the direction of the query, until it has passed enough bytes. It gives
/// back nothing if the table ends before that.
fn last_row_near(query: &mut rusqlite::CachedStatement<'_>, start: i64) -> Result<Option<i64>> {
    let mut rows = query.query([start])?;
    let mut bytes = 0;
    while let Some(row) = rows.next()? {
        // Most of a long body is in blocks of its own. Then at least 489 bytes are in this one.
        let size: i64 = row.get(1)?;
        if size > 4000 {
            bytes += 489;
        } else {
            bytes += size;
        }
        if bytes >= NEAR {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

/// What an index says about a page, and the damage that stopped it, if any.
fn read_index(db: &Connection, page: i64, sql: &str) -> Result<(Vec<Line>, Option<String>)> {
    let mut find = db.prepare_cached(sql)?;
    let mut rows = find.query([page])?;
    let mut lines = vec![];
    loop {
        let row = match or_damage(rows.next().map_err(Error::from))? {
            Ok(Some(row)) => row,
            Ok(None) => return Ok((lines, None)),
            Err(why) => return Ok((lines, Some(why))),
        };
        let key = match row.get_ref(2)? {
            // Damaged text may not be text any more. Then it equals nothing.
            ValueRef::Text(_) => Value::Text(String::new()),
            value => Value::try_from(value).map_err(rusqlite::Error::from)?,
        };
        lines.push(Line { row: row.get(0)?, list: row.get_ref(1)?.as_i64().unwrap_or(-1), key });
    }
}

/// The same check as `read_entry`, but faster. The checksum already shows that the text is the one
/// that was stored, so it only has to have the right id in it.
fn check_entry(id: Option<Uuid>, body: &[u8]) -> Result<()> {
    if let Some(id) = id
        && unpack(body)?.contains(&id.to_string())
    {
        return Ok(());
    }
    // An id can also be written in capitals.
    read_entry(id.as_ref().map(|id| id.as_bytes().as_slice()), body).map(|_| ())
}

fn read_entry(id: Option<&[u8]>, body: &[u8]) -> Result<Entry> {
    let json = unpack(body)?;
    let entry = Entry::parse(&json).map_err(|error| Error::Damaged(format!("an entry can't be read: {error}")))?;
    // The checksum doesn't cover the id the row is stored under, so compare the two.
    if entry.id().as_ref().map(|id| id.as_bytes().as_slice()) != id {
        return Err(Error::Damaged("an entry is stored under the wrong id".into()));
    }
    Ok(entry)
}

/// Finds the row of a page, and checks in the row itself that it is this page.
fn find_page(db: &Connection, id: Uuid) -> Result<(i64, u64)> {
    let (num, version, stored_id) = db
        .prepare_cached("SELECT num, version, id FROM page WHERE num = (SELECT num FROM page WHERE id = ?1)")?
        .query_row([id], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64, row.get::<_, Uuid>(2)?)))
        .optional()?
        .ok_or(Error::NoSuchPage(id))?;
    if stored_id != id {
        return Err(Error::Damaged("the index leads to the wrong page".into()));
    }
    Ok((num, version))
}

/// Makes one edit, and gives back the rows it wrote or removed.
fn apply_edit(db: &Connection, edit: &Edit) -> Result<Vec<i64>> {
    let (page, version) = find_page(db, edit.page)?;
    if version > page::VERSION {
        return Err(Error::NewerPage);
    }
    let mut rows = vec![];
    for change in &edit.changes {
        apply_change(db, page, change, &mut rows)?;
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
    Ok(rows)
}

fn apply_change(db: &Connection, page: i64, change: &Change, rows: &mut Vec<i64>) -> Result<()> {
    match change {
        Change::Add { list, entry, place } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a new entry needs an id".into()))?;
            check_stroke(entry)?;
            if Order::of_entries(db, page, *list).place_of(id)?.is_some() {
                return Err(Error::EntryExists(id));
            }
            check_id_is_free(db, page, *list, entry, id)?;
            if let Place::After(before) = place {
                find_entry(db, page, *list, *before)?;
            }
            let changes = db.total_changes();
            let place = Order::of_entries(db, page, *list).make_room(*place, Error::NoSuchEntry)?;
            if db.total_changes() > changes {
                // The whole list was spaced out to make room.
                let mut all = db.prepare_cached("SELECT rowid FROM entry WHERE page = ?1 AND list = ?2")?;
                for row in all.query_map([page, *list as i64], |row| row.get(0))? {
                    rows.push(row?);
                }
            }
            rows.push(insert(db, page, *list, place, entry)?);
            Ok(())
        }
        Change::Replace { list, entry } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a changed entry needs an id".into()))?;
            check_stroke(entry)?;
            check_id_is_free(db, page, *list, entry, id)?;
            let row = find_entry(db, page, *list, id)?;
            db.prepare_cached("UPDATE entry SET body = ?2 WHERE rowid = ?1")?
                .execute(params![row, pack(entry.json())?])?;
            rows.push(row);
            Ok(())
        }
        Change::Remove { list, id } => {
            let row = find_entry(db, page, *list, *id)?;
            db.prepare_cached("DELETE FROM entry WHERE rowid = ?1")?.execute([row])?;
            rows.push(row);
            Ok(())
        }
        Change::Set { field, json } => {
            let mut head = stored_fields(db, page)?;
            match check_setting(field, json.as_deref())? {
                Some(json) => head.insert(field.clone(), json),
                None => head.remove(field),
            };
            db.execute("UPDATE page SET head = ?2 WHERE num = ?1", params![page, page::write(&head)])?;
            Ok(())
        }
    }
}

/// Finds the row of an entry, and checks in the row itself that it is this entry. One wrong
/// number in an index can lead to a row of another page.
fn find_entry(db: &Connection, page: i64, list: List, id: Uuid) -> Result<i64> {
    let found: Option<i64> = db
        .prepare_cached(
            "SELECT rowid FROM entry INDEXED BY sqlite_autoindex_entry_2 WHERE page = ?1 AND list = ?2 AND id = ?3",
        )?
        .query_row(params![page, list as i64, id], |row| row.get(0))
        .optional()?;
    if let Some(row) = found {
        let mut is_it = db.prepare_cached(
            "SELECT 1 FROM entry NOT INDEXED WHERE rowid = ?4 AND page = ?1 AND list = ?2 AND id = ?3",
        )?;
        if is_it.exists(params![page, list as i64, id, row])? {
            return Ok(row);
        }
        return Err(Error::Damaged("the index leads to another entry".into()));
    }
    // Either the app has a bug, or damage hides the entry from the search above.
    let mut find = db.prepare_cached(
        "SELECT 1 FROM entry INDEXED BY sqlite_autoindex_entry_1 WHERE page = ?1 AND list = ?2 AND id = ?3",
    )?;
    if find.exists(params![page, list as i64, id])? {
        return Err(Error::Damaged("the index doesn't lead to an entry that is there".into()));
    }
    Err(Error::NoSuchEntry(id))
}

/// The page's own fields. They were checked before, so if they can't be read, that's damage.
fn stored_fields(db: &Connection, page: i64) -> Result<page::Fields> {
    let head: String = db.query_row("SELECT head FROM page WHERE num = ?1", [page], |row| row.get(0))?;
    page::fields(&head).map_err(|error| Error::Damaged(format!("the page's own fields: {error}")))
}

/// After an edit that sets the size or paper, checks that the two still go together. Only
/// the end result counts, so one edit can turn a whiteboard into a page of a PDF.
fn check_look(db: &Connection, page: i64, changes: &[Change]) -> Result<()> {
    let sets_look =
        changes.iter().any(|change| matches!(change, Change::Set { field, .. } if field == "size" || field == "paper"));
    if !sets_look {
        return Ok(());
    }
    let head = stored_fields(db, page)?;
    match (head.get("size"), head.get("paper")) {
        (Some(size), Some(paper)) => page::check_fit(size, paper),
        _ => Ok(()),
    }
}

/// Checks one setting, and gives back the JSON to store, without spaces. Saving uses it, and so
/// does the queue, to decide if a newer setting may take the place of an older one. So a new
/// rule about a setting belongs here, or in `page::check_size` and `page::check_paper`, which
/// this calls. Whether the size and the paper go together depends on the page, so that is left
/// to `check_look`.
pub(crate) fn check_setting(field: &str, json: Option<&str>) -> Result<Option<String>> {
    if page::is_fixed(field) {
        return Err(Error::Broken(format!("{field} can't be set")));
    }
    let Some(json) = json else {
        if field == "size" || field == "paper" {
            return Err(Error::Broken(format!("a page needs its {field}")));
        }
        return Ok(None);
    };
    if field == "size" {
        page::check_size(json)?;
    }
    if field == "paper" {
        page::check_paper(json)?;
    }
    Ok(Some(page::checked(json)?))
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

/// Adds a row, and gives back its number.
fn insert(db: &Connection, page: i64, list: List, place: i64, entry: &Entry) -> Result<i64> {
    // SQLite uses the number after the last one without looking. If the last number is damaged,
    // the next can belong to an entry of any page, which would be written over.
    let mut next = db.prepare_cached("SELECT 1 FROM entry WHERE rowid = (SELECT max(rowid) FROM entry) + 1")?;
    if next.exists([])? {
        return Err(Error::Damaged("the rows aren't in order".into()));
    }
    db.prepare_cached("INSERT INTO entry (page, list, place, id, body) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![page, list as i64, place, entry.id(), pack(entry.json())?])?;
    Ok(db.last_insert_rowid())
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

/// Waits until saved data is really on the disk, so losing power is safe too. Apple devices only
/// promise that with fullfsync.
fn wait_for_the_disk(db: &Connection) -> Result<()> {
    db.pragma_update(None, "synchronous", "full")?;
    db.pragma_update(None, "fullfsync", true)?;
    db.pragma_update(None, "checkpoint_fullfsync", true)?;
    Ok(())
}

/// The damaged pages that the note names, and how many rebuilds were started for each. It has one
/// page on each line. A line that can't be read is left out, and then the page is noted again
/// when it's opened.
fn read_note(folder: &Path) -> Vec<(Uuid, u32)> {
    let mut noted = vec![];
    for line in std::fs::read_to_string(folder.join(NOTE)).unwrap_or_default().lines() {
        if let Some((page, tries)) = line.split_once(' ')
            && let (Ok(page), Ok(tries)) = (page.parse(), tries.parse())
        {
            noted.push((page, tries));
        }
    }
    noted
}

fn write_note(folder: &Path, noted: &[(Uuid, u32)]) -> Result<()> {
    let mut text = String::new();
    for (page, tries) in noted {
        text.push_str(&format!("{page} {tries}\n"));
    }
    Ok(std::fs::write(folder.join(NOTE), text)?)
}

/// Rebuilds the library if a page was noted as damaged. Nothing may have it open yet.
///
/// It gives back the noted pages. Nothing that goes wrong here stops the library from opening:
/// then it is as it was, and the damaged pages still say so.
fn rebuild_if_noted(folder: &Path) -> Vec<(Uuid, u32)> {
    let noted = read_note(folder);
    if noted.is_empty() {
        return noted;
    }
    // A killed app may have left one. It's only ever a copy.
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_name().to_string_lossy().starts_with(UNFINISHED) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    if noted.iter().all(|(_, tries)| *tries >= TRIES) {
        return noted;
    }
    // Counted before it starts, because a killed app can't count afterwards.
    let mut counted = noted.clone();
    for (_, tries) in &mut counted {
        *tries = tries.saturating_add(1);
    }
    if write_note(folder, &counted).is_err() {
        return noted;
    }
    match rebuild(folder) {
        // Trying again can't change this.
        Ok(()) | Err(Error::Damaged(_)) => {
            for (_, tries) in &mut counted {
                *tries = TRIES;
            }
            counted
        }
        // These pass, so this try doesn't count.
        Err(Error::Full | Error::Busy | Error::NewerLibrary) => noted,
        // This may pass too. But damage can also look like a device that can't read.
        Err(_) => counted,
    }
}

/// Keeps only those pages in the note that a rebuild didn't mend.
fn settle_note(db: &Connection, folder: &Path, noted: Vec<(Uuid, u32)>) {
    let mut left = vec![];
    for (page, tries) in noted {
        let read = read_page(db, page);
        // An error such as a busy device says nothing about the page.
        let is_unclear = matches!(read, Err(Error::Storage(_) | Error::Busy | Error::Full));
        if is_unclear || may_be_an_index(&read) {
            left.push((page, tries));
        }
    }
    // If this fails, the library is only looked through once more.
    if left.is_empty() {
        let _ = std::fs::remove_file(folder.join(NOTE));
    } else {
        let _ = write_note(folder, &left);
    }
}

/// A file that is removed again, unless it was given another name by then.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Copies the library into a new file from its rows alone, and puts that in the library's place.
/// The old file stays beside it under another name, because the damage may be worse than it looks.
///
/// SQLite can rebuild an index in place, but it first gives the blocks of the old one back. If a
/// damaged index leads to a block with rows, that would cost ink. So the old file is only read.
///
/// If there is no damage that this can mend, nothing changes. `Error::Damaged` means that it can't
/// be mended this way, and any other error may pass.
fn rebuild(folder: &Path) -> Result<()> {
    let file = folder.join(LIBRARY);
    let old = Connection::open(&file)?;
    old.busy_timeout(std::time::Duration::from_secs(1))?;
    let number = |name| old.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    if number("application_id")? != APPLICATION_ID || number("user_version")? != UPGRADES.len() as i64 {
        return Err(Error::NewerLibrary); // Or an older one, which is upgraded first.
    }
    wait_for_the_disk(&old)?;
    // Everything has to be in the one file. This only works if nobody else has the library open.
    let mode: String = old.pragma_update_and_check(None, "journal_mode", "delete", |row| row.get(0))?;
    if mode != "delete" {
        return Err(Error::Busy);
    }
    // From here on, nobody else can write to it.
    old.execute_batch("BEGIN IMMEDIATE")?;
    if is_sound(&old)? {
        return Ok(());
    }

    let copy = Unfinished(folder.join(format!("{UNFINISHED}{}.sqlite", Uuid::new_v4())));
    let new = Connection::open(&copy.0)?;
    fill(&new, &file)?;
    check_rebuilt(&new)?;
    new.close().map_err(|(_, error)| error)?;
    std::fs::OpenOptions::new().write(true).open(&copy.0)?.sync_all()?;

    let kept = keep(&file)?;
    flush_folder(folder)?;
    let mut lock = Some(old);
    if cfg!(windows) {
        // Windows only replaces a file that nobody has open. Nibla only runs its tests there.
        lock = None;
    }
    // This swaps the files in one step, so there is a whole library at every moment.
    if let Err(error) = std::fs::rename(&copy.0, &file) {
        // Only the second name goes. The library still has its own.
        let _ = std::fs::remove_file(kept);
        return Err(error.into());
    }
    drop(lock);
    flush_folder(folder)
}

/// Gives the damaged library a second name, which it keeps when the new one takes the first.
fn keep(file: &Path) -> Result<PathBuf> {
    let mut number = 1;
    loop {
        let kept = file.with_file_name(format!("library.damaged-{number}.sqlite"));
        match std::fs::hard_link(file, &kept) {
            Ok(()) => return Ok(kept),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            // Some disks can't do this at all, so there is no use in trying each time.
            Err(error) => return Err(Error::Damaged(format!("the old library can't be kept: {error}"))),
        }
    }
}

/// Makes sure new names in a folder survive losing power.
fn flush_folder(folder: &Path) -> Result<()> {
    // Windows can't do this for a folder.
    if cfg!(unix) {
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Lets SQLite compare every index with its table. Its quick check doesn't do that, and misses most
/// damage to an index.
fn is_sound(db: &Connection) -> Result<bool> {
    let found = db.query_row("PRAGMA main.integrity_check(1)", [], |row| row.get::<_, String>(0));
    Ok(or_unreadable(found)?.is_some_and(|found| found == "ok"))
}

/// Gives back nothing if damage stopped SQLite from reading. Damage can also make it say that it
/// has no memory, if a length looks like 2 GB.
fn or_unreadable<T>(read: rusqlite::Result<T>) -> Result<Option<T>> {
    if let Err(error) = &read
        && error.sqlite_error_code() == Some(rusqlite::ErrorCode::OutOfMemory)
    {
        return Ok(None);
    }
    Ok(or_damage(read.map_err(Error::from))?.ok())
}

/// Copies all rows of the library in `file` into an empty database. The old library is attached to
/// it as `old` from then on.
fn fill(new: &Connection, file: &Path) -> Result<()> {
    new.busy_timeout(std::time::Duration::from_secs(1))?;
    new.pragma_update(None, "auto_vacuum", "incremental")?;
    wait_for_the_disk(new)?;
    // If this is cut short, the whole file is thrown away, so nothing has to be undone.
    new.pragma_update(None, "journal_mode", "off")?;
    new.pragma_update(None, "cache_size", -32000)?;
    // Checked for all rows at once afterwards.
    new.pragma_update(None, "foreign_keys", false)?;
    #[cfg(test)]
    if FULL.get() {
        new.query_row("PRAGMA max_page_count = 14", [], |_| Ok(()))?;
    }
    for upgrade in UPGRADES {
        new.execute_batch(upgrade)?;
    }
    new.pragma_update(None, "application_id", APPLICATION_ID)?;
    new.pragma_update(None, "user_version", UPGRADES.len() as i64)?;

    let path = file.to_str().ok_or_else(|| Error::Damaged("the library's path isn't text".into()))?;
    new.execute("ATTACH ?1 AS old", [path])?;
    let schema = |name| format!("SELECT type, name, tbl_name, sql FROM {name}.sqlite_schema");
    for (one, other) in [("main", "old"), ("old", "main")] {
        let sql = format!("SELECT EXISTS ({} EXCEPT {})", schema(one), schema(other));
        if new.query_row(&sql, [], |row| row.get(0))? {
            return Err(Error::Damaged("the library's list of tables is damaged".into()));
        }
    }
    for (table, columns) in TABLES {
        // `NOT INDEXED` reads the table itself. The columns are named, because SQLite copies the
        // indexes as they are if it's asked for `*`.
        let sql = format!("INSERT INTO main.{table} ({columns}) SELECT {columns} FROM old.{table} NOT INDEXED");
        new.execute(&sql, [])?;
    }
    Ok(())
}

/// Checks a rebuilt library before it's used, with the old one attached as `old`.
fn check_rebuilt(new: &Connection) -> Result<()> {
    if !is_sound(new)? {
        return Err(Error::Damaged("the rebuilt library isn't sound".into()));
    }
    if new.prepare("PRAGMA main.foreign_key_check")?.exists([])? {
        return Err(Error::Damaged("a row belongs to something that isn't there".into()));
    }
    for (table, columns) in TABLES {
        let mut same = vec![];
        for column in columns.split(", ") {
            same.push(format!("n.{column} IS o.{column}"));
        }
        let sql = format!(
            "SELECT (SELECT count(*) FROM old.{table} NOT INDEXED), (SELECT count(*) FROM main.{table} NOT INDEXED),
                (SELECT count(*) FROM old.{table} o NOT INDEXED
                 CROSS JOIN main.{table} n NOT INDEXED ON n.rowid = o.rowid WHERE {})",
            same.join(" AND ")
        );
        let counts: [i64; 3] = new.query_row(&sql, [], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))?;
        if counts != [counts[0]; 3] {
            return Err(Error::Damaged("the rebuilt library has other rows".into()));
        }
    }
    for (table, indexes) in INDEXES {
        check_rows(new, table, indexes)?;
    }
    Ok(())
}

struct Index {
    name: &'static str,
    columns: &'static [&'static str],
}

/// What an old index says about the rows that were copied.
struct Witness {
    /// It was read to the end, and knows every row by the right values.
    is_whole: bool,
    /// The numbers of rows that it knows, but that the table doesn't have.
    missing: HashSet<i64>,
    odd: Vec<OddLine>,
}

/// A line of an index that says something else than its row.
struct OddLine {
    row: i64,
    key: Vec<Value>,
    /// The rows that the lines before and after it lead to.
    before: Option<i64>,
    after: Option<i64>,
}

/// Compares the rows with the old indexes, to find out which of the two is damaged. The rows may
/// only be trusted if the damage is in the indexes. Otherwise a rebuild would hide that a row
/// vanished, or that it moved to another page.
fn check_rows(new: &Connection, table: &str, indexes: &[Index]) -> Result<()> {
    let rows: i64 = new.query_row(&format!("SELECT count(*) FROM main.{table} NOT INDEXED"), [], |row| row.get(0))?;
    let mut witnesses = vec![];
    for index in indexes {
        witnesses.push(hear(new, table, index, rows)?);
    }
    for (i, witness) in witnesses.iter().enumerate() {
        for row in &witness.missing {
            // A wrong number in one index is known to no other. But a row that vanished is known to
            // all that are fine.
            let is_denied = |(j, other): (usize, &Witness)| j != i && other.is_whole && !other.missing.contains(row);
            if !witnesses.iter().enumerate().any(is_denied) {
                return Err(Error::Damaged(format!("row {row} of {table} is gone")));
            }
        }
        for line in &witness.odd {
            if !is_row_right(new, table, indexes, i, line)? {
                return Err(Error::Damaged(format!("row {} of {table} may be wrong", line.row)));
            }
        }
    }
    Ok(())
}

/// Reads an old index from its start. If damage stops that, the rest is read from its end, so that
/// only what is in between says nothing.
fn hear(new: &Connection, table: &str, index: &Index, rows: i64) -> Result<Witness> {
    let mut witness = Witness { is_whole: false, missing: HashSet::new(), odd: vec![] };
    let right = hear_from(new, table, index, "ASC", &mut witness)?;
    if right.is_none() {
        hear_from(new, table, index, "DESC", &mut witness)?;
    }
    witness.is_whole = right == Some(rows) && witness.odd.is_empty();
    Ok(witness)
}

/// Reads an old index in one direction. Gives back how many lines say the same as their row, or
/// nothing if damage stopped it.
fn hear_from(
    new: &Connection,
    table: &str,
    index: &Index,
    direction: &str,
    witness: &mut Witness,
) -> Result<Option<i64>> {
    let Index { name, columns } = index;
    let (mut keys, mut same, mut order) = (vec![], vec![], vec![]);
    for column in *columns {
        keys.push(format!("i.{column}"));
        same.push(format!("n.{column} IS i.{column}"));
        order.push(format!("i.{column} {direction}"));
    }
    let (keys, same, order) = (keys.join(", "), same.join(" AND "), order.join(", "));
    let sql = format!(
        "SELECT i.rowid, n.rowid IS NOT NULL, n.rowid IS NOT NULL AND {same}, {keys}
         FROM old.{table} i INDEXED BY {name} LEFT JOIN main.{table} n NOT INDEXED ON n.rowid = i.rowid
         ORDER BY {order}"
    );
    let mut find = new.prepare(&sql)?;
    let mut lines = find.query([])?;
    let (mut right, mut last) = (0, None);
    // A line that differs from its row, until the line after it is known.
    let mut waiting: Option<OddLine> = None;
    loop {
        let line = or_unreadable(lines.next())?;
        let row: Option<i64> = match &line {
            Some(Some(line)) => Some(line.get(0)?),
            Some(None) => None,
            // What comes next isn't known. No row has this number.
            None => Some(i64::MIN),
        };
        if let Some(mut odd) = waiting.take() {
            odd.after = row;
            if direction == "DESC" {
                std::mem::swap(&mut odd.before, &mut odd.after);
            }
            witness.odd.push(odd);
        }
        let line = match line {
            Some(Some(line)) => line,
            Some(None) => return Ok(Some(right)),
            None => return Ok(None),
        };
        let row: i64 = line.get(0)?;
        if !line.get::<_, bool>(1)? {
            witness.missing.insert(row);
        } else if line.get::<_, bool>(2)? {
            right += 1;
        } else {
            let mut key = vec![];
            for i in 0..columns.len() {
                // Damaged text may not be text any more. No row has text here.
                key.push(match line.get_ref(3 + i)? {
                    ValueRef::Text(_) => Value::Text(String::new()),
                    value => Value::try_from(value).map_err(rusqlite::Error::from)?,
                });
            }
            waiting = Some(OddLine { row, key, before: last, after: None });
        }
        if witness.odd.len() + witness.missing.len() > MOST_ODD_LINES {
            return Err(Error::Damaged(format!("{name} has too many wrong lines")));
        }
        last = Some(row);
    }
}

/// Decides between a row and a line of an index that say different things.
fn is_row_right(new: &Connection, table: &str, indexes: &[Index], which: usize, line: &OddLine) -> Result<bool> {
    let index = &indexes[which];
    // If the index also has the right line for this row, then this one only has a wrong number.
    if knows(new, table, index, line.row)? {
        return Ok(true);
    }
    let Some(key) = key_of(new, table, index, line.row)? else { return Ok(false) };
    for (i, column) in index.columns.iter().enumerate() {
        if key[i] == line.key[i] {
            continue;
        }
        let is_right = match (table, *column) {
            // Another index has these too.
            (_, "page" | "list" | "notebook") => {
                let mut is_confirmed = false;
                for (j, other) in indexes.iter().enumerate() {
                    if j != which && other.columns.contains(column) {
                        is_confirmed = is_confirmed || knows(new, table, other, line.row)?;
                    }
                }
                is_confirmed
            }
            // An entry and a page have their id in their own text too.
            ("entry", "id") => {
                let sql = "SELECT id, body FROM main.entry WHERE rowid = ?1";
                new.query_row(sql, [line.row], |row| {
                    Ok(read_entry(row.get_ref(0)?.as_blob().ok(), bytes_of(row.get_ref(1)?)).is_ok())
                })?
            }
            ("page", "id") => {
                let sql = "SELECT id, head FROM main.page WHERE num = ?1";
                new.query_row(sql, [line.row], |row| {
                    let id = row.get_ref(0)?.as_blob().ok().and_then(|id| Uuid::from_slice(id).ok());
                    let fields =
                        std::str::from_utf8(bytes_of(row.get_ref(1)?)).ok().and_then(|text| page::fields(text).ok());
                    let known = fields.and_then(|mut fields| fields.remove("id"));
                    Ok(id.is_some_and(|id| known == Some(format!("\"{id}\""))))
                })?
            }
            // Nothing else has the id of a shelf, and nothing is hidden if it's another.
            ("shelf", "id") => true,
            // A wrong value here only matters if it changes the order. The line is still where it
            // was when it was right, so the row has to fit there.
            (_, "place" | "changed") => fits(new, table, index, line, &key)?,
            // A wrong value here hides something. The row is only right if the line can't be.
            (_, "parent") => {
                let sql = "SELECT EXISTS (SELECT 1 FROM main.shelf WHERE num IS ?1 AND kind = 0)";
                let is_folder = line.key[i] == Value::Null || new.query_row(sql, [&line.key[i]], |row| row.get(0))?;
                fits(new, table, index, line, &key)? && !(is_folder && fits(new, table, index, line, &line.key)?)
            }
            (_, "deleted") => {
                let is_deleted = |value: &Value| *value != Value::Null;
                let may_matter = is_deleted(&key[i]) != is_deleted(&line.key[i]);
                fits(new, table, index, line, &key)? && !(may_matter && fits(new, table, index, line, &line.key)?)
            }
            _ => false,
        };
        if !is_right {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The values of a copied row that an index would have.
fn key_of(new: &Connection, table: &str, index: &Index, row: i64) -> Result<Option<Vec<Value>>> {
    let sql = format!("SELECT {} FROM main.{table} WHERE rowid = ?1", index.columns.join(", "));
    let read = |row: &rusqlite::Row| {
        let mut key = vec![];
        for i in 0..index.columns.len() {
            key.push(row.get(i)?);
        }
        Ok(key)
    };
    Ok(new.prepare_cached(&sql)?.query_row([row], read).optional()?)
}

/// True if an old index has a line that says the same as this copied row.
fn knows(new: &Connection, table: &str, index: &Index, row: i64) -> Result<bool> {
    let Some(mut key) = key_of(new, table, index, row)? else { return Ok(false) };
    let mut same = vec![];
    for (i, column) in index.columns.iter().enumerate() {
        same.push(format!("{column} IS ?{}", i + 1));
    }
    key.push(Value::Integer(row));
    let sql = format!(
        "SELECT 1 FROM old.{table} INDEXED BY {} WHERE {} AND rowid = ?{}",
        index.name,
        same.join(" AND "),
        key.len()
    );
    let found = new.prepare_cached(&sql)?.exists(rusqlite::params_from_iter(key));
    Ok(or_unreadable(found)? == Some(true))
}

/// True if these values belong where the line is: between the rows of its two neighbors.
fn fits(new: &Connection, table: &str, index: &Index, line: &OddLine, key: &[Value]) -> Result<bool> {
    let is_in_order = |one: (&[Value], i64), other: (&[Value], i64)| {
        for (one, other) in one.0.iter().zip(other.0) {
            match order_of(one).cmp(&order_of(other)) {
                std::cmp::Ordering::Less => return true,
                std::cmp::Ordering::Greater => return false,
                std::cmp::Ordering::Equal => {}
            }
        }
        one.1 < other.1
    };
    let this = (key, line.row);
    if let Some(row) = line.before {
        match key_of(new, table, index, row)? {
            Some(before) if is_in_order((&before, row), this) => {}
            _ => return Ok(false),
        }
    }
    if let Some(row) = line.after {
        match key_of(new, table, index, row)? {
            Some(after) if is_in_order(this, (&after, row)) => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// Puts values in the order that SQLite sorts them in.
fn order_of(value: &Value) -> (u8, i64, &[u8]) {
    match value {
        Value::Null => (0, 0, &[]),
        Value::Integer(number) => (1, *number, &[]),
        // The copied rows have no fractions or text here, and damaged lines fit nowhere.
        Value::Real(_) | Value::Text(_) => (3, 0, &[]),
        Value::Blob(bytes) => (2, 0, bytes),
    }
}

#[cfg(test)]
thread_local! {
    /// Makes a rebuilt library run out of room, as if the device were full.
    static FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

    /// If the device is full, the library opens as it was, and is mended once there is room again.
    #[test]
    fn a_full_device_only_puts_a_rebuild_off() {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Notes", None, None, std::slice::from_ref(&page)).unwrap();
        for _ in 0..200 {
            let entry = Entry::parse(&format!(r#"{{"id":"{}"}}"#, Uuid::new_v4())).unwrap();
            library.change(page.id(), vec![Change::Add { list: List::Items, entry, place: Place::End }]);
        }
        let healthy = library.page(page.id()).unwrap();
        drop(library);
        let file = folder.path().join(LIBRARY);
        let db = Connection::open(&file).unwrap();
        db.pragma_update(None, "journal_mode", "delete").unwrap();
        let sql = "SELECT rootpage FROM sqlite_schema WHERE name = 'sqlite_autoindex_entry_1'";
        let root: u32 = db.query_row(sql, [], |row| row.get(0)).unwrap();
        drop(db);
        let mut bytes = std::fs::read(&file).unwrap();
        bytes[(root as usize - 1) * 4096] ^= 0x40;
        std::fs::write(&file, &bytes).unwrap();

        // More often than a rebuild may be tried, because these don't count.
        for _ in 0..TRIES + 2 {
            FULL.set(true);
            let library = Library::open(folder.path()).unwrap();
            FULL.set(false);
            let shown = library.page(page.id()).unwrap();
            assert!(shown.damage().is_some());
            assert_eq!(shown.list(List::Items).len(), 200);
            drop(library);
            for file in std::fs::read_dir(folder.path()).unwrap() {
                let name = file.unwrap().file_name().into_string().unwrap();
                assert!([LIBRARY, NOTE].contains(&name.as_str()), "{name} takes up room");
            }
        }
        let mended = Library::open(folder.path()).unwrap().page(page.id()).unwrap();
        assert_eq!(mended, healthy);
        assert!(!folder.path().join(NOTE).exists());
    }

    /// If the app is killed during each rebuild, it must open without one some day.
    #[test]
    fn a_rebuild_is_only_started_a_few_times() {
        let folder = tempfile::tempdir().unwrap();
        drop(Store::open(folder.path()).unwrap());
        let page = Uuid::new_v4();
        for (tries, expected) in [(0, 1), (TRIES - 1, TRIES), (TRIES, TRIES)] {
            let other = Store::open(folder.path()).unwrap();
            write_note(folder.path(), &[(page, tries)]).unwrap();
            // Someone else has the library open, so the rebuild can't start, and isn't counted.
            assert_eq!(rebuild_if_noted(folder.path()), [(page, tries)]);
            drop(other);
            assert_eq!(read_note(folder.path()), [(page, expected)]);
        }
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
