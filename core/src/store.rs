//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.
//!
//! What is promised when the disk damages the file:
//!
//! - What SQLite can still read opens, and what is damaged is reported and never erased.
//! - An edit is only called saved after each new entry was found again through both indexes.
//!   If that fails, or if other ink would disappear, the edit is handed back.
//!
//! What is not promised:
//!
//! - A file whose first block or lists of blocks are damaged may not open at all, and a page
//!   whose id is damaged isn't found under its old id.
//! - Damage that reaches the disk after an edit was saved can still hurt that edit.
//! - Each block of the file starts with a few numbers that say where it has free room. If one
//!   of those is damaged, SQLite can write new ink over an old entry. That entry is then
//!   reported as damaged, but it can't be brought back.
//! - With damage in several spots at once, spacing out a full list can hide old rows, and an
//!   entry can show in the wrong order.
//! - The page's own fields have no checksum, so a changed letter in them, such as in a color,
//!   isn't noticed. If damage makes them look shorter than they are, new ink makes that final.
//! - The shelf isn't covered.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::ffi::SQLITE_CONSTRAINT_ROWID;
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::order::{GAP, Nearby, Order, new_number};
use crate::page::{self, Change, DamagedEntry, DamagedHead, Entry, List, Page, Place};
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

/// Why a change couldn't be made.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The change itself can't be made, so it goes back to whoever sent it.
    Refused(Error),
    /// SQLite gave an error. Its own code is kept, because it tells whether the device or
    /// damage is to blame.
    Database(rusqlite::Error),
    /// Damage is in the way of one step, and there may be a way around it.
    Blocked(Step, String),
}

/// The steps of saving an edit that can be done in another way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Looking at the rows next to the one that is written.
    Looking,
    /// Writing a row where the numbers of the rows are out of order.
    Writing,
    /// Raising the page's `changed`.
    Dating,
    /// Reading the page's own row.
    Opening,
}

/// What everything that takes part in saving an edit gives back.
pub(crate) type Attempt<T> = std::result::Result<T, Failure>;

impl Failure {
    /// True if saved data is damaged. Trying again later won't help then, but it may help
    /// if the device failed.
    fn is_damage(&self) -> bool {
        let error = match self {
            Failure::Refused(_) => return false,
            Failure::Blocked(..) => return true,
            Failure::Database(error) => error,
        };
        match error {
            // The kind of value in a column is wrong.
            rusqlite::Error::InvalidColumnType(..)
            | rusqlite::Error::FromSqlConversionFailure(..)
            | rusqlite::Error::IntegralValueOutOfRange(..) => true,
            // The tables' own rules are only broken when a damaged row is written again.
            _ => matches!(
                error.sqlite_error_code(),
                Some(
                    ErrorCode::DatabaseCorrupt
                        | ErrorCode::NotADatabase
                        | ErrorCode::ConstraintViolation
                        | ErrorCode::TypeMismatch
                )
            ),
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Refused(error)
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Failure::Database(error)
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Refused(error) => error,
            Failure::Database(error) => error.into(),
            Failure::Blocked(_, why) => Error::Damaged(why),
        }
    }
}

/// How to save around damage that got in the way of an earlier try.
#[derive(Default)]
struct Detour {
    /// Set once `unreadable` was looked for.
    has_looked: bool,
    /// Rows that SQLite can't read, so they mustn't be touched.
    unreadable: HashSet<i64>,
    /// Don't look at the rows next to a new one, because SQLite can't read their block.
    without_looking: bool,
    /// Store new rows before all others in the file instead of after them.
    at_start: bool,
    /// Leave the page's `changed` as it is. Its picture may then be out of date, but the ink
    /// is saved.
    undated: bool,
    /// The number and version of the page, if SQLite can't read them while it saves.
    page: Option<(i64, u64)>,
    /// Put new entries at the end of their list, because the other rows can't be moved or
    /// the place asked for can't be read. The order is a little wrong, but the ink is saved.
    at_end: bool,
}

/// What is remembered during one try to save.
struct Attempting<'a> {
    detour: &'a Detour,
    /// The number for the next new row. Set once the last rows were found to be in order.
    next_number: Option<i64>,
}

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

    /// Reads a page. What the disk damaged is reported in the page, and the rest opens.
    pub fn page(&self, id: Uuid) -> Result<Page> {
        // One transaction, so the page can't change between the two reads.
        let tx = self.db.unchecked_transaction()?;
        let (num, version) = find_damaged_page(&tx, id)?;
        let (changed, stored) = match read_page_row(&tx, num) {
            // The entries are fine, so the page opens without its own fields.
            Err(Failure::Blocked(Step::Opening, _)) => (None, vec![]),
            other => other?,
        };
        let text = head_text(&stored);
        if version > page::VERSION {
            return newer_page(text?, id, version);
        }
        let mut damaged_head = None;
        let mut head = match text.and_then(|text| page::stored_head(text, id, version)) {
            Ok(head) => head,
            Err(error) => {
                damaged_head = Some(DamagedHead { why: reason(error), stored });
                page::stand_in_head(id, changed.unwrap_or(0) as i64)?
            }
        };
        // If the date can't be read, the one from when the page was made has to do.
        let changed = match changed {
            Some(changed) => changed,
            None => page::number(&head, "changed")?,
        };
        head.insert("changed".into(), changed.to_string());

        let mut lists = [vec![], vec![], vec![]];
        let mut damaged = vec![];
        // The rows are read one by one, so that one SQLite can't read doesn't hide the rest.
        for listed in list_rows(&tx, num)? {
            let Listed { row, list: stored_list, is_repeated } = listed;
            let list = list_of(stored_list);
            let mut stored = Row { id: None, body: vec![], entry: Err(Error::Damaged(REPEATED.into())) };
            if !is_repeated {
                stored = read_row(&tx, row, &HashSet::new())?;
            }
            let why = match (list, stored.entry) {
                (Some(list), Ok(entry)) => {
                    lists[list as usize].push(entry);
                    continue;
                }
                (None, _) => format!("there is no list {stored_list}"),
                (Some(_), Err(error)) => reason(error),
            };
            damaged.push(DamagedEntry {
                list,
                id: stored.id.as_deref().and_then(|id| Uuid::from_slice(id).ok()),
                why,
                stored_list,
                stored_id: stored.id,
                stored_body: stored.body,
                after: list.map_or(0, |list| lists[list as usize].len()),
            });
        }
        let mut page = Page::from_store(id, version, head, lists);
        page.damaged = damaged;
        page.damaged_head = damaged_head;
        Ok(page)
    }

    /// Saves every edit, in order, and gives back those that made no sense or met damage.
    /// If the device fails, nothing is saved and all of them can be tried again.
    ///
    /// Damage can make several edits fail together too. Sent one by one, each of them is
    /// then saved or given back, so none of them has to wait for the damage to go away.
    ///
    /// See the top of this file for what "saved" promises on a damaged disk.
    pub fn apply<'a>(&mut self, edits: impl Iterator<Item = &'a Edit> + Clone) -> Result<Vec<(usize, Error)>> {
        let mut detour = Detour::default();
        let is_single = edits.clone().count() == 1;
        // Each round sets one more part of the detour, so this ends.
        loop {
            let failure = match self.try_to_apply(edits.clone(), &detour) {
                Ok(rejected) => return Ok(rejected),
                Err(failure) => failure,
            };
            if !failure.is_damage() {
                return Err(failure.into());
            }
            if self.find_detour(&mut detour, &failure, edits.clone(), is_single)? {
                continue;
            }
            if !is_single {
                return Err(failure.into());
            }
            let why = match failure {
                Failure::Refused(error) => reason(error),
                Failure::Database(error) => error.to_string(),
                Failure::Blocked(_, why) => why,
            };
            return Ok(vec![(0, Error::Damaged(why))]);
        }
    }

    /// Looks for a way to save around the damage that caused this failure. False if every
    /// way was tried.
    fn find_detour<'a>(
        &self,
        detour: &mut Detour,
        failure: &Failure,
        mut edits: impl Iterator<Item = &'a Edit> + Clone,
        is_single: bool,
    ) -> Result<bool> {
        // Once SQLite itself fails to read a row, it refuses to write anything else in that
        // transaction. So find such rows first, and then save without touching them.
        // Otherwise one of them would keep all later ink on its page off the disk.
        if !detour.has_looked {
            detour.has_looked = true;
            match self.find_unreadable(edits.clone()) {
                Ok(unreadable) => detour.unreadable = unreadable,
                // Then the other ways have to do without.
                Err(failure) if failure.is_damage() => {}
                Err(failure) => return Err(failure.into()),
            }
            if !detour.unreadable.is_empty() {
                return Ok(true);
            }
        }
        // The other ways cost something, so they're only for an edit that is known to need them.
        if !is_single {
            return Ok(false);
        }
        if let Failure::Blocked(Step::Opening, _) = failure {
            let (None, Some(edit)) = (detour.page, edits.next()) else { return Ok(false) };
            detour.page = Some(find_damaged_page(&self.db, edit.page)?);
            return Ok(true);
        }
        let way = match failure {
            Failure::Blocked(Step::Looking, _) => &mut detour.without_looking,
            Failure::Blocked(Step::Writing, _) => &mut detour.at_start,
            Failure::Blocked(Step::Dating, _) => &mut detour.undated,
            _ => &mut detour.at_end,
        };
        let is_new = !*way;
        *way = true;
        Ok(is_new)
    }

    /// The rows that these edits name but SQLite can't read.
    fn find_unreadable<'a>(&self, edits: impl Iterator<Item = &'a Edit>) -> Attempt<HashSet<i64>> {
        let mut unreadable = HashSet::new();
        let mut find = self.db.prepare_cached(
            "SELECT entry.rowid FROM entry JOIN page ON page.num = entry.page WHERE page.id = ?1 AND entry.id = ?2",
        )?;
        for edit in edits {
            for change in &edit.changes {
                let id = match change {
                    Change::Add { entry, .. } | Change::Replace { entry, .. } => entry.id(),
                    Change::Remove { id, .. } => Some(*id),
                    Change::Set { .. } => None,
                };
                let Some(id) = id else { continue };
                let mut rows = find.query([edit.page, id])?;
                while let Some(row) = rows.next()? {
                    let row = row.get(0)?;
                    if read_bytes(&self.db, row)?.is_none() {
                        unreadable.insert(row);
                    }
                }
            }
        }
        Ok(unreadable)
    }

    fn try_to_apply<'a>(
        &mut self,
        edits: impl Iterator<Item = &'a Edit>,
        detour: &Detour,
    ) -> Attempt<Vec<(usize, Error)>> {
        #[cfg(test)]
        if std::mem::take(&mut self.panic_next) {
            panic!("a test asked for this");
        }
        let mut rejected = vec![];
        let mut attempting = Attempting { detour, next_number: None };
        let mut tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (i, edit) in edits.enumerate() {
            let entry = tx.savepoint()?;
            match apply_edit(&entry, edit, &mut attempting) {
                Ok(()) => entry.commit()?,
                Err(failure @ (Failure::Database(_) | Failure::Blocked(..))) => return Err(failure),
                Err(Failure::Refused(error @ (Error::Storage(_) | Error::Full | Error::Busy))) => {
                    return Err(error.into());
                }
                Err(Failure::Refused(error)) => rejected.push((i, error)), // Dropping `entry` undoes this edit alone.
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
    if find_page_number(db, page.id())?.is_some() {
        return Err(Error::PageExists(page.id()));
    }
    // A newer page may not have this field. Its own copy is what counts.
    let changed = page::number(&page.head, "changed").unwrap_or(0) as i64;
    // Damaged parts go in with the bytes they have, so that a copy of a page loses no ink. Only
    // two things can't be kept: a list that isn't a number becomes -1, and an id that isn't
    // bytes is left out.
    let head = match &page.damaged_head {
        Some(damaged) => damaged.stored.clone(),
        None => page::write(&page.head).into_bytes(),
    };
    // A page whose number is already in use would hide another page.
    let (num, nearby) = new_number(db, "page", false)?;
    let Some(num) = num.filter(|_| nearby.is_in_order()) else {
        return Err(Error::Damaged("the numbers of the pages are out of order".into()));
    };
    db.prepare_cached(
        "INSERT INTO page (num, id, notebook, place, version, changed, head)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, CAST(?7 AS TEXT))",
    )?
    .execute(params![num, page.id(), notebook, place, page.version() as i64, changed, head])?;
    let detour = Detour::default();
    let mut attempting = Attempting { detour: &detour, next_number: None };
    for list in List::ALL {
        for (i, entry) in page.list(list).iter().enumerate() {
            insert(db, num, list, (i as i64 + 1) * GAP, entry, &mut attempting)?;
        }
    }
    for (i, entry) in page.damaged.iter().enumerate() {
        // In the gap after the good entries that come before it.
        let place = entry.after as i64 * GAP + i as i64 + 1;
        let copy = |id: Option<&[u8]>| {
            write_new_row(
                db,
                num,
                entry.stored_list,
                place,
                id,
                &entry.stored_body,
                &mut Attempting { detour: &detour, next_number: None },
            )
        };
        match copy(entry.stored_id.as_deref()) {
            // Damage can leave two rows with the same id. The id is also in the body, so
            // leaving it out loses less than leaving out the row.
            Err(Failure::Database(error)) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
                copy(None)?;
            }
            other => other?,
        }
    }
    Ok(())
}

/// Newer pages are stored whole, so if one is damaged there is nothing left to show.
fn newer_page(json: &str, id: Uuid, version: u64) -> Result<Page> {
    match Page::parse(json) {
        Ok(page) if page.id() == id && page.version() == version => Ok(page),
        Ok(_) => Err(Error::Damaged("the page's own fields: the id or version is wrong".into())),
        Err(error) => Err(Error::Damaged(format!("the page's own fields: {error}"))),
    }
}

/// The text of an error, without "something saved is damaged" in front.
fn reason(error: Error) -> String {
    match error {
        Error::Damaged(why) => why,
        other => other.to_string(),
    }
}

fn find_page_number(db: &Connection, id: Uuid) -> Attempt<Option<i64>> {
    // The index on ids has the number too, so damage to the rest of the row doesn't matter.
    Ok(db.prepare_cached("SELECT num FROM page WHERE id = ?1")?.query_row([id], |row| row.get(0)).optional()?)
}

/// Finds a page's number and version. If damage left no version there, the page's own fields
/// say it too. If those are damaged as well, it's taken for a page of this version.
fn find_page(db: &Connection, id: Uuid) -> Attempt<(i64, u64)> {
    let num = find_page_number(db, id)?.ok_or(Error::NoSuchPage(id))?;
    let read = db
        .prepare_cached("SELECT version, id IS ?2 FROM page WHERE num = ?1")?
        .query_row(params![num, id], |row| Ok((row.get_ref(0)?.as_i64().unwrap_or(0), row.get(1)?)));
    let wrong_page = || Error::Damaged("the index leads to the wrong page".into());
    let (version, has_id): (i64, bool) = match read {
        Ok(read) => read,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(wrong_page().into()),
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => {
            return Err(Failure::Blocked(Step::Opening, error.to_string()));
        }
        Err(error) => return Err(error.into()),
    };
    if !has_id {
        // Either the index is damaged or the id in the row. The page's own fields say it too.
        let (_, stored) = read_page_row(db, num)?;
        let fields = head_text(&stored).and_then(page::fields).unwrap_or_default();
        if fields.get("id") != Some(&format!("\"{id}\"")) {
            return Err(wrong_page().into());
        }
    }
    if version > page::VERSION as i64 {
        // Newer pages are stored whole. If this one has rows, its version is damaged.
        let has_rows = db.prepare_cached("SELECT 1 FROM entry WHERE page = ?1")?.exists([num])?;
        if has_rows {
            return Ok((num, page::VERSION));
        }
    }
    if version > 0 {
        return Ok((num, version as u64));
    }
    let (_, stored) = read_page_row(db, num)?;
    let fields = head_text(&stored).and_then(page::fields);
    let version = fields.and_then(|fields| page::number(&fields, "version")).unwrap_or(0);
    if version > 0 { Ok((num, version)) } else { Ok((num, page::VERSION)) }
}

/// The same, but it doesn't give up if SQLite can't read the page's row. After that, SQLite
/// refuses to write in the same transaction.
fn find_damaged_page(db: &Connection, id: Uuid) -> Attempt<(i64, u64)> {
    match find_page(db, id) {
        Err(Failure::Blocked(Step::Opening, _)) => {
            let num = find_page_number(db, id)?.ok_or(Error::NoSuchPage(id))?;
            Ok((num, page::VERSION))
        }
        other => other,
    }
}

/// When a page changed, and its own fields as they are stored. The date is `None` if damage
/// left something else there. No fields at all count as damaged fields.
fn read_page_row(db: &Connection, num: i64) -> Attempt<(Option<u64>, Vec<u8>)> {
    let sql = "SELECT changed, CAST(head AS BLOB) FROM page WHERE num = ?1";
    let read = db.prepare_cached(sql)?.query_row([num], |row| {
        let changed = row.get_ref(0)?.as_i64().ok().and_then(|changed| u64::try_from(changed).ok());
        // As bytes, because damaged text may not be text any more.
        let head: Option<Vec<u8>> = row.get(1)?;
        Ok((changed.filter(|changed| *changed <= page::LARGEST_NUMBER), head.unwrap_or_default()))
    });
    match read {
        // Damage to the kind of one value can move the others past the end of the row.
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => {
            Err(Failure::Blocked(Step::Opening, error.to_string()))
        }
        other => Ok(other?),
    }
}

const REPEATED: &str = "the index lists another entry in its place";

/// A row that belongs to a page, as an index lists it.
struct Listed {
    row: i64,
    /// Damage can turn the number of a list into something else. No list has the number -1.
    list: i64,
    /// True if this row was already listed. Then the entry that belongs here can't be found.
    is_repeated: bool,
}

/// Lists the rows of a page in order. Two indexes know them. Damage to one can hide a row or
/// all that come after it, so rows that only the other one knows go at the end of their list.
fn list_rows(db: &Connection, page: i64) -> Attempt<Vec<Listed>> {
    let (first, first_error) =
        read_index(db, page, "SELECT rowid, list FROM entry WHERE page = ?1 ORDER BY list, place")?;
    // It's the index on (page, id, list), which SQLite named itself.
    let sql = "SELECT rowid, list FROM entry INDEXED BY sqlite_autoindex_entry_2 WHERE page = ?1";
    let (second, second_error) = read_index(db, page, sql)?;
    if let (Some(error), Some(_)) = (first_error, second_error) {
        return Err(error.into());
    }
    let mut others: HashMap<i64, i64> = HashMap::new();
    for (row, list) in &second {
        others.insert(*row, *list);
    }
    let mut seen = HashSet::new();
    let mut listed = vec![];
    // An index can lead to the wrong row, so where the two differ, the row itself decides.
    let mut check = db.prepare_cached("SELECT 1 FROM entry WHERE rowid = ?1 AND +page = ?2 AND +list = ?3")?;
    let mut belongs = |row: i64, list: i64| -> Attempt<bool> {
        match check.exists([row, page, list]) {
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => Ok(false),
            other => Ok(other?),
        }
    };
    for (row, mut list) in first {
        if let Some(&other) = others.get(&row)
            && other != list
            && belongs(row, other)?
        {
            list = other;
        }
        let is_repeated = !seen.insert(row);
        listed.push(Listed { row, list, is_repeated });
    }
    for (row, list) in second {
        if !seen.contains(&row) && belongs(row, list)? {
            seen.insert(row);
            listed.push(Listed { row, list, is_repeated: false });
        }
    }
    Ok(listed)
}

/// What an index says, and the damage that stopped it, if any.
type IndexRead = (Vec<(i64, i64)>, Option<rusqlite::Error>);

fn read_index(db: &Connection, page: i64, sql: &str) -> Attempt<IndexRead> {
    let mut find = db.prepare_cached(sql)?;
    let mut rows = find.query([page])?;
    let mut found = vec![];
    loop {
        match rows.next() {
            Ok(Some(row)) => found.push((row.get(0)?, row.get_ref(1)?.as_i64().unwrap_or(-1))),
            Ok(None) => return Ok((found, None)),
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => {
                return Ok((found, Some(error)));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn apply_edit(db: &Connection, edit: &Edit, attempting: &mut Attempting) -> Attempt<()> {
    let (page, version) = match attempting.detour.page {
        Some(page) => page,
        None => find_page(db, edit.page)?,
    };
    if version > page::VERSION {
        return Err(Error::NewerPage.into());
    }
    for change in &edit.changes {
        apply_change(db, edit.page, page, change, attempting)?;
    }
    check_look(db, page, &edit.changes)?;
    if attempting.detour.undated {
        return Ok(());
    }
    // The device's clock may have been set back, but every edit must still raise
    // `changed`, because that is how the app knows a page's picture is out of date.
    // It stops at the largest number the format allows, which no real clock reaches.
    //
    // One damaged bit can make SQLite take the head for bytes, and it refuses to write those
    // back. The cast only calls them text again, and changes none of them. It would change a
    // number, though, so such a head stays as it is and `changed` isn't raised.
    let raised = db
        .prepare_cached(
            "UPDATE page SET changed = min(max(changed + 1, ?2), ?3), head = CAST(head AS TEXT)
             WHERE num = ?1 AND typeof(head) IN ('text', 'blob')",
        )?
        .execute(params![page, page::now() as i64, page::LARGEST_NUMBER as i64]);
    match raised {
        Ok(_) => Ok(()),
        // Another column of this row is damaged. An old picture of the page is not as bad as
        // ink that can't be saved.
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => Ok(()),
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => {
            Err(Failure::Blocked(Step::Dating, error.to_string()))
        }
        Err(error) => Err(error.into()),
    }
}

fn apply_change(
    db: &Connection,
    page_id: Uuid,
    page: i64,
    change: &Change,
    attempting: &mut Attempting,
) -> Attempt<()> {
    let detour = attempting.detour;
    let unreadable = &detour.unreadable;
    match change {
        Change::Add { list, entry, place } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a new entry needs an id".into()))?;
            check_stroke(entry)?;
            let order = Order::of_entries(db, page, *list);
            if order.has(id)? {
                return Err(Error::EntryExists(id).into());
            }
            check_id_is_free(db, (page_id, page), *list, entry, id, unreadable)?;
            let place =
                if detour.at_end { find_end(&order, *place)? } else { order.make_room(*place, Error::NoSuchEntry)? };
            insert(db, page, *list, place, entry, attempting)
        }
        Change::Replace { list, entry } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a changed entry needs an id".into()))?;
            check_stroke(entry)?;
            check_id_is_free(db, (page_id, page), *list, entry, id, unreadable)?;
            let row = find_good_row(db, page, *list, id, unreadable)?;
            let body = pack(entry.json())?;
            write_near(db, row, nearby(db, row, detour)?, || {
                db.prepare_cached("UPDATE entry SET body = ?2 WHERE rowid = ?1")?.execute(params![row, body])?;
                Ok(())
            })?;
            check_saved(db, row, page, *list as i64, Some(id.as_bytes()), &body)
        }
        Change::Remove { list, id } => {
            let row = find_good_row(db, page, *list, *id, unreadable)?;
            // SQLite erases the line in the index that has the row's place. If damage gave the
            // row the place of another one, that one would vanish too.
            if row_at_its_place(db, row)? != Some(row) {
                return Err(Error::Damaged("the place of an entry is damaged".into()).into());
            }
            write_near(db, row, nearby(db, row, detour)?, || {
                db.prepare_cached("DELETE FROM entry WHERE rowid = ?1")?.execute([row])?;
                Ok(())
            })
        }
        Change::Set { field, json } => {
            if page::is_fixed(field) {
                return Err(Error::Broken(format!("{field} can't be set")).into());
            }
            let (_, stored) = read_page_row(db, page)?;
            // Writing a damaged head again would erase what is left of it, so this refuses.
            let mut head = page::stored_head(head_text(&stored)?, page_id, page::VERSION)?;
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
                    return Err(Error::Broken(format!("a page needs its {field}")).into());
                }
                None => head.remove(field),
            };
            db.execute("UPDATE page SET head = ?2 WHERE num = ?1", params![page, page::write(&head)])?;
            Ok(())
        }
    }
}

/// The end of a list, for an entry that can't go where it should. An entry that is asked to
/// go after one that isn't there is still refused.
fn find_end(order: &Order, place: Place) -> Attempt<i64> {
    if let Place::After(id) = place
        && !order.has(id)?
    {
        return Err(Error::NoSuchEntry(id).into());
    }
    let end = order.end()?;
    Ok(end.ok_or_else(|| Error::Damaged("damage leaves no room for a new entry".into()))?)
}

fn head_text(stored: &[u8]) -> Result<&str> {
    std::str::from_utf8(stored).map_err(|error| Error::Damaged(format!("the page's own fields: {error}")))
}

/// After an edit that sets the size or paper, checks that the two still go together. Only
/// the end result counts, so one edit can turn a whiteboard into a page of a PDF.
fn check_look(db: &Connection, page: i64, changes: &[Change]) -> Attempt<()> {
    let sets_look =
        changes.iter().any(|change| matches!(change, Change::Set { field, .. } if field == "size" || field == "paper"));
    if !sets_look {
        return Ok(());
    }
    let head: String = db.query_row("SELECT head FROM page WHERE num = ?1", [page], |row| row.get(0))?;
    let head = page::fields(&head)?;
    match (head.get("size"), head.get("paper")) {
        (Some(size), Some(paper)) => Ok(page::check_fit(size, paper)?),
        _ => Ok(()),
    }
}

/// Stops the app from saving ink that can't be drawn.
fn check_stroke(entry: &Entry) -> Result<()> {
    if entry.kind() == Some("stroke") { Stroke::from_entry(entry).map(|_| ()) } else { Ok(()) }
}

/// Looks for the id in the other lists. `Page::parse` follows the same rule, so any
/// page that can be imported can also be changed.
fn check_id_is_free(
    db: &Connection,
    (page_id, page): (Uuid, i64),
    list: List,
    entry: &Entry,
    id: Uuid,
    unreadable: &HashSet<i64>,
) -> Attempt<()> {
    if id == page_id {
        return Err(Error::EntryExists(id).into());
    }
    let mut find = db.prepare_cached("SELECT rowid, list FROM entry WHERE page = ?1 AND id = ?2 AND list <> ?3")?;
    let mut rows = find.query(params![page, id, list as i64])?;
    while let Some(row) = rows.next()? {
        // Damage to one entry must not stop the writer from changing another one.
        let Some(other_list) = row.get_ref(1)?.as_i64().ok().and_then(list_of) else { continue };
        let other = match read_row(db, row.get(0)?, unreadable)?.entry {
            Ok(other) => other,
            // A damaged item that shares its id with a line can only be the one that drew it.
            Err(_) => Entry::parse(r#"{"kind":"line"}"#)?,
        };
        if !page::may_share_id((list, entry), (other_list, &other)) {
            return Err(Error::EntryExists(id).into());
        }
    }
    Ok(())
}

fn list_of(number: i64) -> Option<List> {
    let index = usize::try_from(number).ok()?;
    List::ALL.get(index).copied()
}

/// One row of the table `entry`: the bytes as they are stored, and the entry they hold.
struct Row {
    id: Option<Vec<u8>>,
    body: Vec<u8>,
    /// Always `Error::Damaged` if it can't be read.
    entry: Result<Entry>,
}

/// Reads one row, unless it is one of the `unreadable` ones. It only fails if the device
/// does, not if the row is damaged.
fn read_row(db: &Connection, row: i64, unreadable: &HashSet<i64>) -> Attempt<Row> {
    let mut found = None;
    if !unreadable.contains(&row) {
        found = read_bytes(db, row)?;
    }
    match found {
        Some((id, body)) => {
            let entry = read_entry(id.as_deref(), &body);
            Ok(Row { id, body, entry })
        }
        None => {
            let entry = Err(Error::Damaged("the database can't read an entry".into()));
            Ok(Row { id: None, body: vec![], entry })
        }
    }
}

type Bytes = (Option<Vec<u8>>, Vec<u8>);

/// The id and body of a row as they are stored. `None` if SQLite itself finds damage, for
/// example in how a long row is spread over the file.
fn read_bytes(db: &Connection, row: i64) -> Attempt<Option<Bytes>> {
    // The cast keeps the bytes of a body that damage turned into text. The checksum in the
    // body tells whether they are all right.
    let sql = "SELECT id, CAST(body AS BLOB) FROM entry WHERE rowid = ?1";
    let found = db.prepare_cached(sql)?.query_row([row], |row| {
        // An id is only good as bytes, because no change could find it as anything else.
        let id = row.get_ref(0)?.as_blob().ok().map(<[u8]>::to_vec);
        // Damage can even make SQLite say that there is no body.
        let body: Option<Vec<u8>> = row.get(1)?;
        Ok((id, body.unwrap_or_default()))
    });
    match found {
        Ok(found) => Ok(Some(found)),
        // The list of rows names a row that isn't there.
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => Ok(None),
        Err(error) => Err(error.into()),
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

/// Finds a row that is about to be replaced or removed. A damaged one is refused, because
/// what is left of it may be the only copy of someone's ink.
fn find_good_row(db: &Connection, page: i64, list: List, id: Uuid, unreadable: &HashSet<i64>) -> Attempt<i64> {
    let row = db
        .prepare_cached("SELECT rowid FROM entry WHERE page = ?1 AND list = ?2 AND id = ?3")?
        .query_row(params![page, list as i64, id], |row| row.get(0))
        .optional()?
        .ok_or(Error::NoSuchEntry(id))?;
    read_row(db, row, unreadable)?.entry?;
    // The index says which row to look in, and it can be damaged too. So ask the row itself,
    // or another entry could be overwritten.
    let is_it = db
        .prepare_cached("SELECT page IS ?2 AND list IS ?3 AND id IS ?4 FROM entry WHERE rowid = ?1")?
        .query_row(params![row, page, list as i64, id], |row| row.get(0))?;
    if is_it { Ok(row) } else { Err(Error::Damaged("the index leads to the wrong entry".into()).into()) }
}

/// The rows next to one that is about to be written. `None` if they can't be looked at.
fn nearby(db: &Connection, row: i64, detour: &Detour) -> Attempt<Option<Nearby>> {
    if detour.without_looking {
        return Ok(None);
    }
    Ok(Some(Nearby::around(db, row).map_err(cannot_look)?))
}

fn cannot_look(error: rusqlite::Error) -> Failure {
    if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) {
        return Failure::Blocked(Step::Looking, error.to_string());
    }
    error.into()
}

/// Writes one row. If the numbers of the rows next to it are out of order, it also makes sure
/// that every row that could be found before can still be found.
fn write_near(db: &Connection, row: i64, nearby: Option<Nearby>, write: impl FnOnce() -> Attempt<()>) -> Attempt<()> {
    let Some(nearby) = nearby.filter(|nearby| !nearby.is_in_order()) else {
        return write();
    };
    let before = nearby.look_up(db, row)?;
    write()?;
    if nearby.look_up(db, row)? == before {
        return Ok(());
    }
    Err(Failure::Blocked(Step::Writing, "saving this would hide other entries".into()))
}

/// The row that the index has for the place that this row says it is at.
fn row_at_its_place(db: &Connection, row: i64) -> Attempt<Option<i64>> {
    let sql = "SELECT listed.rowid FROM entry AS stored CROSS JOIN entry AS listed INDEXED BY sqlite_autoindex_entry_1
        ON listed.page = stored.page AND listed.list = stored.list AND listed.place = stored.place
        WHERE stored.rowid = ?1";
    Ok(db.prepare_cached(sql)?.query_row([row], |row| row.get(0)).optional()?)
}

fn insert(
    db: &Connection,
    page: i64,
    list: List,
    place: i64,
    entry: &Entry,
    attempting: &mut Attempting,
) -> Attempt<()> {
    let body = pack(entry.json())?;
    let id = entry.id();
    let id = id.as_ref().map(|id| id.as_bytes().as_slice());
    write_new_row(db, page, list as i64, place, id, &body, attempting)
}

/// Adds a row to the table `entry`, and makes sure that it can be read back.
fn write_new_row(
    db: &Connection,
    page: i64,
    list: i64,
    place: i64,
    id: Option<&[u8]>,
    body: &[u8],
    attempting: &mut Attempting,
) -> Attempt<()> {
    let detour = attempting.detour;
    let mut near = None;
    let mut number = attempting.next_number;
    if number.is_none() && !detour.without_looking {
        let (free, nearby) = new_number(db, "entry", detour.at_start).map_err(cannot_look)?;
        number = free;
        near = Some(nearby);
    } else if number.is_none() {
        number =
            db.query_row("SELECT coalesce(max(rowid), 0) FROM entry", [], |row| row.get::<_, i64>(0))?.checked_add(1);
    }
    let blocked = |why: &str| Failure::Blocked(Step::Writing, why.into());
    let number = number.ok_or_else(|| blocked("there is no number left for a new entry"))?;
    // At the end of the table and in order, the next one can go right after this one.
    let is_end = !detour.at_start && near.as_ref().is_some_and(|near| near.is_in_order() && near.is_before(number));
    write_near(db, number, near, || {
        let sql = "INSERT INTO entry (rowid, page, list, place, id, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
        match db.prepare_cached(sql)?.execute(params![number, page, list, place, id, body]) {
            Err(error)
                if error.sqlite_error().is_some_and(|error| error.extended_code.get() == SQLITE_CONSTRAINT_ROWID) =>
            {
                Err(blocked("the number for a new entry is taken"))
            }
            other => Ok(other.map(|_| ())?),
        }
    })?;
    if is_end || attempting.next_number.is_some() {
        attempting.next_number = number.checked_add(1);
    }
    check_saved(db, number, page, list, id, body)
}

/// Makes sure that a row that was just written holds what it should, and that both indexes
/// lead to it. Opening the page finds it through those.
fn check_saved(db: &Connection, row: i64, page: i64, list: i64, id: Option<&[u8]>, body: &[u8]) -> Attempt<()> {
    let sql = "SELECT page IS ?2 AND list IS ?3 AND id IS ?4 AND body IS ?5 FROM entry WHERE rowid = ?1";
    let is_right =
        db.prepare_cached(sql)?.query_row(params![row, page, list, id, body], |row| row.get(0)).optional()?;
    let mut is_found = is_right == Some(true) && row_at_its_place(db, row)? == Some(row);
    if is_found && id.is_some() {
        let sql =
            "SELECT rowid FROM entry INDEXED BY sqlite_autoindex_entry_2 WHERE page = ?1 AND id = ?2 AND list = ?3";
        let found = db.prepare_cached(sql)?.query_row(params![page, id, list], |row| row.get(0)).optional()?;
        is_found = found == Some(row);
    }
    if is_found { Ok(()) } else { Err(Failure::Blocked(Step::Writing, "a saved entry can't be read back".into())) }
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

    fn item(text: &str) -> Entry {
        Entry::parse(&format!(r#"{{"id":"{}","text":"{text}"}}"#, Uuid::new_v4())).unwrap()
    }

    fn edit(page: &Page, change: Change) -> Arc<Edit> {
        Arc::new(Edit::new(page.id(), vec![change]))
    }

    /// A stored page with four items, of which the second and third are damaged.
    fn damaged_page() -> (tempfile::TempDir, Store, Page) {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let mut page = Page::blank("null", PAPER).unwrap();
        page.lists[0] = vec![item("one"), item("two"), item("three"), item("four")];
        library.new_notebook("Old", None, None, std::slice::from_ref(&page)).unwrap();
        drop(library);
        let store = Store::open(folder.path()).unwrap();
        for entry in &page.lists[0][1..3] {
            let changed =
                store.db.execute("UPDATE entry SET body = substr(body, 1, 9) WHERE id = ?1", [entry.id()]).unwrap();
            assert_eq!(changed, 1);
        }
        (folder, store, page)
    }

    #[test]
    fn a_preview_treats_damaged_entries_as_the_real_save_does() {
        let (_folder, mut store, page) = damaged_page();
        let ids: Vec<Uuid> = page.lists[0].iter().filter_map(Entry::id).collect();
        let list = List::Items;
        let edits = [
            edit(&page, Change::Remove { list, id: ids[1] }),
            edit(&page, Change::Add { list, entry: page.lists[0][2].clone(), place: Place::End }),
            edit(&page, Change::Add { list, entry: item("after a damaged one"), place: Place::After(ids[1]) }),
            edit(&page, Change::Add { list, entry: item("after a good one"), place: Place::After(ids[0]) }),
            edit(&page, Change::Add { list, entry: item("last"), place: Place::End }),
        ];
        let before = store.page(page.id()).unwrap();
        assert_eq!(before.damaged().len(), 2);
        let mut preview = Store::preview(&before, &edits).unwrap();
        assert!(preview.has_unsaved_changes());
        let rejected = store.apply(edits.iter().map(|edit| &**edit)).unwrap();
        assert_eq!(rejected.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1]);
        let mut saved = store.page(page.id()).unwrap();
        // Only the time may differ.
        for page in [&mut preview, &mut saved] {
            page.head.remove("changed");
            page.unsaved = false;
        }
        assert_eq!(preview, saved);
        assert_eq!(saved.damaged().len(), 2);
        assert_eq!(saved.list(list).len(), 5);
    }

    #[test]
    fn unsaved_ink_shows_even_if_the_page_head_is_damaged() {
        for head in ["x'ff'", "x'7b'"] {
            let (_folder, store, page) = damaged_page();
            store.db.execute(&format!("UPDATE page SET head = CAST({head} AS TEXT)"), []).unwrap();
            let ink = item("new");
            let edits = [
                edit(&page, Change::Set { field: "bookmark".into(), json: Some("true".into()) }),
                edit(&page, Change::Add { list: List::Items, entry: ink.clone(), place: Place::End }),
            ];
            let shown = Store::preview(&store.page(page.id()).unwrap(), &edits).unwrap();
            assert_eq!(shown.list(List::Items).last(), Some(&ink));
            assert_eq!(shown.field("bookmark"), None);
            assert_eq!(shown.damaged().len(), 2);
            assert!(shown.damaged_head().is_some());
            assert!(shown.has_unsaved_changes());
        }
    }

    /// Damage to an index can make it list one row twice, or two rows under one id.
    #[test]
    fn a_page_that_lists_an_entry_twice_still_shows_unsaved_ink() {
        let (folder, store, page) = damaged_page();
        let ids: Vec<Uuid> = page.lists[0].iter().filter_map(Entry::id).collect();
        store.db.pragma_update(None, "journal_mode", "delete").unwrap();
        drop(store);
        let file = folder.path().join("library.sqlite");
        let good = std::fs::read(&file).unwrap();
        // In the index on places, the row's number comes right after the place.
        let mut key = (4 * GAP).to_be_bytes()[2..].to_vec();
        key.push(4);
        let mut found = false;
        for (at, part) in good.windows(7).enumerate() {
            if part != key {
                continue;
            }
            found = true;
            let mut bad = good.clone();
            bad[at + 6] = 1;
            std::fs::write(&file, &bad).unwrap();
            let store = Store::open(folder.path()).unwrap();
            let before = store.page(page.id()).unwrap();
            assert_eq!(before.list(List::Items).iter().filter(|entry| entry.id() == Some(ids[0])).count(), 1);
            assert!(before.list(List::Items).contains(&page.lists[0][3]), "the other index still knows it");
            let ink = item("new");
            let add = edit(&page, Change::Add { list: List::Items, entry: ink.clone(), place: Place::End });
            let shown = Store::preview(&before, &[add]).unwrap();
            assert_eq!(shown.list(List::Items).last(), Some(&ink));
        }
        assert!(found);
        std::fs::write(&file, &good).unwrap();
        // Two damaged rows whose list can't be read may share an id, as a typed line does.
        let store = Store::open(folder.path()).unwrap();
        let mut twice = store.page(page.id()).unwrap();
        for damaged in &mut twice.damaged {
            damaged.list = None;
            damaged.stored_list = -1;
            damaged.stored_id = Some(ids[1].as_bytes().to_vec());
        }
        assert_eq!(Store::preview(&twice, &[]).unwrap().damaged().len(), 2);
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
