//! The database. Each stroke, line and hint is its own row, so saving a stroke
//! writes that row and the page's date, and never touches the rest of the page.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::order::{GAP, Order};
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
}

/// What everything that takes part in saving an edit gives back.
pub(crate) type Attempt<T> = std::result::Result<T, Failure>;

impl Failure {
    /// True if saved data is damaged. Trying again later won't help then, but it may help
    /// if the device failed.
    fn is_damage(&self) -> bool {
        let Failure::Database(error) = self else { return false };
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
        }
    }
}

/// How to save around damage that got in the way of an earlier try.
#[derive(Default)]
struct Detour {
    /// Rows that SQLite can't read, so they mustn't be touched.
    unreadable: HashSet<i64>,
    /// Put new entries at the end of their list, because the other rows can't be moved or
    /// the place asked for can't be read. The order is a little wrong, but the ink is saved.
    at_end: bool,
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
        let (num, version) = find_page(&tx, id)?;
        // As bytes, because damaged text may not be text any more.
        let (changed, stored): (i64, Vec<u8>) =
            tx.query_row("SELECT changed, CAST(head AS BLOB) FROM page WHERE num = ?1", [num], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        let text = head_text(&stored);
        if version > page::VERSION {
            return newer_page(text?, id, version);
        }
        let mut damaged_head = None;
        let mut head = match text.and_then(|text| page::stored_head(text, id, version)) {
            Ok(head) => head,
            Err(error) => {
                damaged_head = Some(DamagedHead { why: reason(error), stored });
                page::stand_in_head(id, changed)?
            }
        };
        head.insert("changed".into(), changed.to_string());

        let mut lists = [vec![], vec![], vec![]];
        let mut damaged = vec![];
        // The rows are read one by one, so that one SQLite can't read doesn't hide the rest.
        let mut rows = tx.prepare_cached("SELECT rowid, list FROM entry WHERE page = ?1 ORDER BY list, place")?;
        let mut rows = rows.query([num])?;
        while let Some(row) = rows.next()? {
            // Damage can turn the number into something else. No list has the number -1.
            let stored_list = row.get_ref(1)?.as_i64().unwrap_or(-1);
            let list = list_of(stored_list);
            let stored = read_row(&tx, row.get(0)?, &HashSet::new())?;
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

    /// Saves every edit, in order, and gives back those that made no sense.
    /// If the device fails, nothing is saved and all of them can be tried again.
    ///
    /// Damage can make several edits fail together too. Sent one by one, each of them is
    /// then saved or given back, so none of them has to wait for the damage to go away.
    pub fn apply<'a>(&mut self, edits: impl Iterator<Item = &'a Edit> + Clone) -> Result<Vec<(usize, Error)>> {
        let mut detour = Detour::default();
        let first_failure = match self.try_to_apply(edits.clone(), &detour) {
            Ok(rejected) => return Ok(rejected),
            Err(failure) => failure,
        };
        if !first_failure.is_damage() {
            return Err(first_failure.into());
        }
        // Once SQLite itself fails to read a row, it refuses to write anything else in that
        // transaction. So find such rows first, and then save without touching them.
        // Otherwise one of them would keep all later ink on its page off the disk.
        match self.find_unreadable(edits.clone()) {
            Ok(unreadable) => detour.unreadable = unreadable,
            // Then the last try below has to do without.
            Err(failure) if failure.is_damage() => {}
            Err(failure) => return Err(failure.into()),
        }
        if !detour.unreadable.is_empty() {
            match self.try_to_apply(edits.clone(), &detour) {
                Ok(rejected) => return Ok(rejected),
                Err(failure) if failure.is_damage() => {}
                Err(failure) => return Err(failure.into()),
            }
        }
        // The last try changes the order, so it's only for an edit that is known to need it.
        if edits.clone().count() != 1 {
            return Err(first_failure.into());
        }
        detour.at_end = true;
        match self.try_to_apply(edits, &detour) {
            Ok(rejected) => Ok(rejected),
            Err(failure) if failure.is_damage() => {
                let why = match failure {
                    Failure::Refused(error) => reason(error),
                    Failure::Database(error) => error.to_string(),
                };
                Ok(vec![(0, Error::Damaged(why))])
            }
            Err(failure) => Err(failure.into()),
        }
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
        let mut tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (i, edit) in edits.enumerate() {
            let entry = tx.savepoint()?;
            match apply_edit(&entry, edit, detour) {
                Ok(()) => entry.commit()?,
                Err(failure @ Failure::Database(_)) => return Err(failure),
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
        if let Err(error) = store.apply(edits.iter().map(|edit| &**edit)) {
            if page.damaged_head.is_none() {
                return Err(error);
            }
            // Setting a field of a damaged head can fail as if the device did. The real save
            // is stuck on that edit too, but the ink after it must still be shown.
            for edit in edits {
                let _ = store.apply(std::iter::once(&**edit));
            }
        }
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
    // Damaged parts go in exactly as they were, so that a copy of a page loses nothing.
    let head = match &page.damaged_head {
        Some(damaged) => damaged.stored.clone(),
        None => page::write(&page.head).into_bytes(),
    };
    db.prepare_cached(
        "INSERT INTO page (id, notebook, place, version, changed, head) VALUES (?1, ?2, ?3, ?4, ?5, CAST(?6 AS TEXT))",
    )?
    .execute(params![page.id(), notebook, place, page.version() as i64, changed, head])?;
    let num = db.last_insert_rowid();
    for list in List::ALL {
        for (i, entry) in page.list(list).iter().enumerate() {
            insert(db, num, list, (i as i64 + 1) * GAP, entry)?;
        }
    }
    for (i, entry) in page.damaged.iter().enumerate() {
        // In the gap after the good entries that come before it.
        let place = entry.after as i64 * GAP + i as i64 + 1;
        db.prepare_cached(INSERT_ENTRY)?.execute(params![
            num,
            entry.stored_list,
            place,
            entry.stored_id,
            entry.stored_body
        ])?;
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

fn find_page(db: &Connection, id: Uuid) -> Attempt<(i64, u64)> {
    let found = db
        .prepare_cached("SELECT num, version FROM page WHERE id = ?1")?
        .query_row([id], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))
        .optional()?;
    Ok(found.ok_or(Error::NoSuchPage(id))?)
}

fn apply_edit(db: &Connection, edit: &Edit, detour: &Detour) -> Attempt<()> {
    let (page, version) = find_page(db, edit.page)?;
    if version > page::VERSION {
        return Err(Error::NewerPage.into());
    }
    for change in &edit.changes {
        apply_change(db, page, change, detour)?;
    }
    check_look(db, page, &edit.changes)?;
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
        Err(error) => Err(error.into()),
    }
}

fn apply_change(db: &Connection, page: i64, change: &Change, detour: &Detour) -> Attempt<()> {
    let unreadable = &detour.unreadable;
    match change {
        Change::Add { list, entry, place } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a new entry needs an id".into()))?;
            check_stroke(entry)?;
            let order = Order::of_entries(db, page, *list);
            if order.has(id)? {
                return Err(Error::EntryExists(id).into());
            }
            check_id_is_free(db, page, *list, entry, id, unreadable)?;
            let place =
                if detour.at_end { find_end(&order, *place)? } else { order.make_room(*place, Error::NoSuchEntry)? };
            insert(db, page, *list, place, entry)?;
            Ok(())
        }
        Change::Replace { list, entry } => {
            let id = entry.id().ok_or_else(|| Error::Broken("a changed entry needs an id".into()))?;
            check_stroke(entry)?;
            check_id_is_free(db, page, *list, entry, id, unreadable)?;
            let row = find_good_row(db, page, *list, id, unreadable)?;
            db.prepare_cached("UPDATE entry SET body = ?2 WHERE rowid = ?1")?
                .execute(params![row, pack(entry.json())?])?;
            Ok(())
        }
        Change::Remove { list, id } => {
            let row = find_good_row(db, page, *list, *id, unreadable)?;
            db.prepare_cached("DELETE FROM entry WHERE rowid = ?1")?.execute([row])?;
            Ok(())
        }
        Change::Set { field, json } => {
            if page::is_fixed(field) {
                return Err(Error::Broken(format!("{field} can't be set")).into());
            }
            // As bytes, because damaged text may not be text any more.
            let (id, version, stored): (Uuid, i64, Vec<u8>) =
                db.query_row("SELECT id, version, CAST(head AS BLOB) FROM page WHERE num = ?1", [page], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
            // Writing a damaged head again would erase what is left of it, so this refuses.
            let mut head = page::stored_head(head_text(&stored)?, id, version as u64)?;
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
    page: i64,
    list: List,
    entry: &Entry,
    id: Uuid,
    unreadable: &HashSet<i64>,
) -> Attempt<()> {
    let page_id: Uuid = db.prepare_cached("SELECT id FROM page WHERE num = ?1")?.query_row([page], |row| row.get(0))?;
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

const INSERT_ENTRY: &str = "INSERT INTO entry (page, list, place, id, body) VALUES (?1, ?2, ?3, ?4, ?5)";

fn insert(db: &Connection, page: i64, list: List, place: i64, entry: &Entry) -> Attempt<()> {
    db.prepare_cached(INSERT_ENTRY)?.execute(params![page, list as i64, place, entry.id(), pack(entry.json())?])?;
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
