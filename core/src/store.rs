//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.
//!
//! When the disk damages the file, one rule keeps ink safe: a page that is known to be damaged
//! is never written to. It opens with every entry that can be read, and every edit to it is
//! handed back. To know about damage in time, a page is read whole and checked before the first
//! edit to it after the library opens.
//!
//! This is what that can't do:
//!
//! - A page is checked when it opens and before the first edit to it, not at every edit. If the
//!   disk damages it after that, the next edit may not notice.
//! - Pages share the blocks of the file. An edit to a healthy page can rearrange a block that
//!   also holds a damaged page, and that can cost entries of either page. Once damage is known,
//!   the page that was written is checked again before each save counts, which finds some of
//!   this. The other pages in the block aren't checked.
//! - Each block also says where it has free room. Reading a page doesn't show whether that is
//!   right. If it's wrong, SQLite can write new ink over an old entry. Before the first save,
//!   SQLite looks for this in the whole file, and if it finds any, each written page is checked
//!   again as above. That finds most of these, not all.
//! - The page's own fields have no checksum, so a changed letter in them, such as in a color,
//!   isn't noticed.
//! - The shelf doesn't follow this rule. Moving, deleting or restoring a page changes that
//!   page's own row, even if the page is damaged. It never changes the page's entries.
//! - If the first block of the file is damaged, the library may not open at all. A page whose
//!   own row can't be found doesn't open, and may look as if it doesn't exist.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::order::{GAP, Order};
use crate::page::{self, Change, DamagedEntry, Entry, List, Page};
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

/// What stopped a save, with the page that was being saved, if that is clear.
type Failure = (Option<Uuid>, Error);

pub(crate) struct Store {
    pub(crate) db: Connection,
    /// The pages that were checked since the library opened. If a page is damaged, it says how,
    /// and then the page is never written to.
    checked: HashMap<Uuid, Option<String>>,
    /// Whether SQLite found damage anywhere in the file before the first save.
    is_file_damaged: Option<bool>,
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
            checked: HashMap::new(),
            is_file_damaged: None,
            #[cfg(test)]
            panic_next: false,
        })
    }

    /// Reads a page. If something in it is damaged, the rest still opens, and from then on the
    /// page can't be changed.
    pub fn page(&mut self, id: Uuid) -> Result<Page> {
        // One transaction, so the page can't change between two reads.
        let tx = self.db.unchecked_transaction()?;
        let mut read = read_page(&tx, id);
        drop(tx);
        match &mut read {
            Ok(page) => match &page.damage {
                Some(why) => self.mark_damaged(id, why.clone()),
                // Saving may have met damage that doesn't show here.
                None => page.damage = self.damage(id).map(str::to_owned),
            },
            Err(Error::Damaged(why)) => self.mark_damaged(id, why.clone()),
            Err(_) => {}
        }
        read
    }

    /// Why a page can't be written to, if it is known to be damaged.
    fn damage(&self, page: Uuid) -> Option<&str> {
        self.checked.get(&page)?.as_deref()
    }

    /// The first reason stays, because damage found later often follows from it.
    fn mark_damaged(&mut self, page: Uuid, why: String) {
        self.checked.entry(page).or_default().get_or_insert(why);
    }

    /// Reads a whole page before the first edit to it, to find out if it's damaged. This only
    /// fails if the device does.
    fn check(&mut self, page: Uuid) -> Result<()> {
        if self.checked.contains_key(&page) {
            return Ok(());
        }
        match self.page(page) {
            Ok(_) => {
                self.checked.entry(page).or_default();
                Ok(())
            }
            // The edits to it are refused later, one by one.
            Err(Error::Damaged(_) | Error::NoSuchPage(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Asks SQLite to look at every block of the file, also at where each has free room, which
    /// reading a page doesn't show. It can't tell which pages are hit, so it stops no edits.
    /// A block that the device can't read counts too, because other pages must still save.
    fn find_file_damage(&self) -> bool {
        let answer = self.db.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0));
        answer != Ok("ok".into())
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
        if self.is_file_damaged.is_none() {
            self.is_file_damaged = Some(self.find_file_damage());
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
                Err((Some(page), Error::Damaged(why))) => self.mark_damaged(page, why),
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
        let mut pages = HashSet::new();
        for (i, edit) in edits.enumerate() {
            match self.damage(edit.page) {
                Some(why) => rejected.push((i, Error::Damaged(why.to_owned()))),
                None => {
                    writable.push((i, edit));
                    pages.insert(edit.page);
                }
            }
        }
        if writable.is_empty() {
            return Ok(rejected);
        }
        let only_page = if pages.len() == 1 { Some(writable[0].1.page) } else { None };
        let unclear = |error: rusqlite::Error| (only_page, error.into());

        let is_file_damaged = self.is_file_damaged == Some(true) || self.checked.values().any(Option::is_some);
        let mut tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(unclear)?;
        for (i, edit) in writable {
            let entry = tx.savepoint().map_err(unclear)?;
            match apply_edit(&entry, edit) {
                Ok(()) => entry.commit().map_err(unclear)?,
                Err(error @ (Error::Storage(_) | Error::Full | Error::Busy | Error::Damaged(_))) => {
                    return Err((Some(edit.page), error));
                }
                Err(error) => rejected.push((i, error)), // Dropping `entry` undoes this edit alone.
            }
        }
        if is_file_damaged {
            // The damage may be in a block that these pages use too.
            for page in pages {
                let damage = match read_page(&tx, page) {
                    Ok(page) => page.damage,
                    Err(Error::Damaged(why)) => Some(why),
                    Err(Error::NoSuchPage(_)) => None,
                    Err(error) => return Err((Some(page), error)),
                };
                if let Some(why) = damage {
                    return Err((Some(page), Error::Damaged(why)));
                }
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
        insert_page(&db, db.last_insert_rowid(), GAP, page)?;
        let mut store = Store {
            db,
            // It was only just written, so there is no need to read it once more.
            checked: HashMap::from([(page.id(), None)]),
            is_file_damaged: Some(false),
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

/// Stores a new page. A damaged one is refused, because the copy would look complete without
/// the entries that can't be read.
pub(crate) fn insert_page(db: &Connection, notebook: i64, place: i64, page: &Page) -> Result<()> {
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
fn read_page(db: &Connection, id: Uuid) -> Result<Page> {
    let row = read_page_row(db, id)?;
    let text =
        std::str::from_utf8(&row.head).map_err(|error| Error::Damaged(format!("the page's own fields: {error}")));
    if row.version > page::VERSION {
        // Newer pages are stored whole, so if one is damaged there is nothing left to show.
        let mut page = page::stored_newer_page(text?, id, row.version)?;
        page.damage = row.damage;
        return Ok(page);
    }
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
    Ok(page)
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
/// or all that come after it, so entries that only the other one knows go at the end.
///
/// It also says so if the indexes and the rows don't agree on everything. Then the entries may
/// be fine, but writing could lose some of them.
fn list_entries(db: &Connection, page: i64) -> Result<(Vec<Listed>, Option<String>)> {
    let (first, first_damage) = read_index(
        db,
        page,
        "SELECT rowid, list, place FROM entry INDEXED BY sqlite_autoindex_entry_1 WHERE page = ?1 ORDER BY list, place",
    )?;
    let (second, second_damage) =
        read_index(db, page, "SELECT rowid, list, id FROM entry INDEXED BY sqlite_autoindex_entry_2 WHERE page = ?1")?;
    if let (Some(why), Some(_)) = (&first_damage, &second_damage) {
        return Err(Error::Damaged(why.clone()));
    }
    let place_of = |line: &Line| if let Value::Integer(place) = line.key { place } else { 0 };
    // SQLite finds things by halving, so it only finds all of them if they're in order.
    let mut agrees = first_damage.is_none()
        && second_damage.is_none()
        && first.len() == second.len()
        && first.windows(2).all(|pair| (pair[0].list, place_of(&pair[0])) < (pair[1].list, place_of(&pair[1])))
        && second.windows(2).all(|pair| sort_key(&pair[0]) < sort_key(&pair[1]));

    let mut by_row: HashMap<i64, &Line> = HashMap::new();
    for line in &second {
        by_row.insert(line.row, line);
    }
    let mut seen = HashSet::new();
    let mut listed = vec![];
    let mut find = db.prepare_cached("SELECT page, list, place, id, body FROM entry WHERE rowid = ?1")?;
    let lines = first.iter().map(|line| (line, true)).chain(second.iter().map(|line| (line, false)));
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

/// The order of the index on ids. Entries without an id come first.
fn sort_key(line: &Line) -> (&[u8], i64, i64) {
    (bytes_of(ValueRef::from(&line.key)), line.list, line.row)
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

fn read_entry(id: Option<&[u8]>, body: &[u8]) -> Result<Entry> {
    let json = unpack(body)?;
    let entry = Entry::parse(&json).map_err(|error| Error::Damaged(format!("an entry can't be read: {error}")))?;
    // The checksum doesn't cover the id the row is stored under, so compare the two.
    if entry.id().as_ref().map(|id| id.as_bytes().as_slice()) != id {
        return Err(Error::Damaged("an entry is stored under the wrong id".into()));
    }
    Ok(entry)
}

/// Finds a page that was checked before, so its row can be trusted.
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
            let mut head = stored_fields(db, page)?;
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
