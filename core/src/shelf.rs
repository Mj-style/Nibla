//! Folders and notebooks, and which pages are in them.
//!
//! Deleting only marks something as deleted, so everything can be brought back.
//! What's inside a deleted folder isn't marked: it's out of sight because the folder is.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use crate::ink::is_color;
use crate::order::Order;
use crate::page::{LARGEST_NUMBER, Page, Place, now};
use crate::store::{Store, insert_page};
use crate::{Error, Library, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Holds folders and notebooks.
    Folder,
    /// Holds pages. A quick note, a whiteboard or an opened PDF is a notebook too.
    Notebook,
}

/// What the home page shows for one folder or notebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub id: Uuid,
    pub kind: Kind,
    pub name: String,
    /// `#rrggbbaa`, or `None` for the app's usual color.
    pub color: Option<String>,
    /// The folder it's in. `None` means the home page.
    pub parent: Option<Uuid>,
    /// Times are milliseconds since 1970, in UTC.
    pub created: u64,
    /// When it was last renamed or recolored, or when the newest of its pages was
    /// written on. So it can go back if that page is moved out or deleted.
    pub changed: u64,
    /// When it was deleted, if it was. `None` for something that is only out of
    /// sight because a folder around it was deleted.
    pub deleted: Option<u64>,
    /// How many pages it holds, without deleted ones. 0 for a folder.
    pub pages: u64,
    /// Says what is wrong if the disk damaged something shown here. It is still listed, so that
    /// nobody thinks it has vanished, and what it holds can still be opened.
    ///
    /// Then a name that can't be read is empty, and a date that can't be read is 0. If its two
    /// records of which folder it's in don't agree, it's listed in both. An id that can't be read
    /// is replaced by one that only works for reading what is inside, until the damage is repaired.
    ///
    /// `None` doesn't promise that all is well. A changed letter in a name can't be noticed.
    pub damage: Option<String>,
}

/// One page in a notebook's list of pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageListing {
    pub id: Uuid,
    /// If this has changed, a saved thumbnail is out of date.
    pub changed: u64,
    /// Says what is wrong if the page's own row is damaged. It is still listed, in its place as
    /// far as that can be told, and a date that can't be read is 0. If no id can be read, it has
    /// one that doesn't open.
    ///
    /// `None` doesn't promise that the whole page is fine, because listing doesn't read the ink.
    /// [`Page::damage`] tells that once the page is open.
    pub damage: Option<String>,
}

/// Everything here is on the disk when it returns, or nothing has changed.
/// These wait for the disk, so call them off the app's main thread.
impl Library {
    /// What is in a folder, by name. `None` is the home page.
    pub fn contents(&self, folder: Option<Uuid>) -> Result<Vec<Listing>> {
        self.store().contents(folder)
    }

    /// One folder or notebook, even if it has been deleted.
    pub fn listing(&self, id: Uuid) -> Result<Listing> {
        self.store().listing(id)
    }

    pub fn new_folder(&self, name: &str, color: Option<&str>, parent: Option<Uuid>) -> Result<Uuid> {
        self.store().new_shelf(Kind::Folder, name, color, parent, &[])
    }

    pub fn new_notebook(&self, name: &str, color: Option<&str>, parent: Option<Uuid>, pages: &[Page]) -> Result<Uuid> {
        self.store().new_shelf(Kind::Notebook, name, color, parent, pages)
    }

    pub fn rename(&self, id: Uuid, name: &str) -> Result<()> {
        self.store().rename(id, name)
    }

    pub fn recolor(&self, id: Uuid, color: Option<&str>) -> Result<()> {
        self.store().recolor(id, color)
    }

    /// Moves folders and notebooks into a folder, or to the home page. If a folder
    /// moves, anything inside it that is named too stays inside it.
    pub fn move_to(&self, ids: &[Uuid], parent: Option<Uuid>) -> Result<()> {
        self.store().move_to(ids, parent)
    }

    /// Deletes folders and notebooks. If a folder is deleted, anything inside it that
    /// is named too stays inside it, and comes back with it. They can all be brought back with [`Library::restore`].
    pub fn delete(&self, ids: &[Uuid]) -> Result<()> {
        self.store().delete(ids)
    }

    /// Brings back deleted folders and notebooks, with everything in them. They go
    /// where they were, or to the home page if that folder is deleted too.
    pub fn restore(&self, ids: &[Uuid]) -> Result<()> {
        self.store().restore(ids)
    }

    /// Deleted folders and notebooks, newest first.
    pub fn deleted(&self) -> Result<Vec<Listing>> {
        self.store().deleted()
    }

    /// The pages of a notebook, in order. Works for a deleted notebook too.
    pub fn pages(&self, notebook: Uuid) -> Result<Vec<PageListing>> {
        self.store().pages(notebook, false)
    }

    /// Pages deleted from a notebook, in the order they had.
    pub fn deleted_pages(&self, notebook: Uuid) -> Result<Vec<PageListing>> {
        self.store().pages(notebook, true)
    }

    /// Adds new or imported pages together, keeping their order.
    pub fn add_pages(&self, notebook: Uuid, place: Place, pages: &[Page]) -> Result<()> {
        self.store().add_pages(notebook, place, pages)
    }

    /// Moves pages to a place in the same notebook or another, keeping the order given.
    pub fn move_pages(&self, pages: &[Uuid], notebook: Uuid, place: Place) -> Result<()> {
        self.store().move_pages(pages, notebook, place)
    }

    pub fn delete_pages(&self, pages: &[Uuid]) -> Result<()> {
        self.store().delete_pages(pages)
    }

    /// Brings deleted pages back to where they were in their notebook.
    pub fn restore_pages(&self, pages: &[Uuid]) -> Result<()> {
        self.store().restore_pages(pages)
    }
}

/// The value of `Listing::changed`, in a query that calls the shelf `s`.
const SHOWN_CHANGED: &str =
    "max(s.changed, coalesce((SELECT max(changed) FROM page WHERE notebook = s.num AND deleted IS NULL), 0))";

/// The start of every query that reads listings.
fn listing_sql() -> String {
    format!(
        "SELECT s.id, s.kind, s.name, s.color, p.id, s.created, s.deleted, {SHOWN_CHANGED},
            (SELECT count(*) FROM page WHERE notebook = s.num AND deleted IS NULL)
        FROM shelf s LEFT JOIN shelf p ON p.num = s.parent"
    )
}

fn read_listing(row: &Row) -> rusqlite::Result<Listing> {
    let time = |i| row.get::<_, i64>(i).map(|time| time as u64);
    Ok(Listing {
        id: row.get(0)?,
        kind: if row.get::<_, i64>(1)? == Kind::Folder as i64 { Kind::Folder } else { Kind::Notebook },
        name: row.get(2)?,
        color: row.get(3)?,
        parent: row.get(4)?,
        created: time(5)?,
        deleted: row.get::<_, Option<i64>>(6)?.map(|time| time as u64),
        changed: time(7)?,
        pages: time(8)?,
        damage: None,
    })
}

impl Store {
    fn begin(&mut self) -> Result<Transaction<'_>> {
        Ok(self.db.transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    fn contents(&self, folder: Option<Uuid>) -> Result<Vec<Listing>> {
        let tx = self.db.unchecked_transaction()?;
        let folder = folder.map(|id| live(&tx, id, Some(Kind::Folder))).transpose()?;
        let sql = format!(
            "{} WHERE s.parent IS ?1 AND s.deleted IS NULL ORDER BY s.name COLLATE NOCASE, s.num",
            listing_sql()
        );
        let mut rows = tx.prepare_cached(&sql)?;
        Ok(rows.query_map([folder], read_listing)?.collect::<rusqlite::Result<_>>()?)
    }

    fn listing(&self, id: Uuid) -> Result<Listing> {
        let mut find = self.db.prepare_cached(&format!("{} WHERE s.id = ?1", listing_sql()))?;
        find.query_row([id], read_listing).optional()?.ok_or(Error::NotInLibrary(id))
    }

    fn deleted(&self) -> Result<Vec<Listing>> {
        let mut rows = self.db.prepare_cached(&format!(
            "{} WHERE s.deleted IS NOT NULL ORDER BY s.deleted DESC, s.num DESC",
            listing_sql()
        ))?;
        Ok(rows.query_map([], read_listing)?.collect::<rusqlite::Result<_>>()?)
    }

    fn new_shelf(
        &mut self,
        kind: Kind,
        name: &str,
        color: Option<&str>,
        parent: Option<Uuid>,
        pages: &[Page],
    ) -> Result<Uuid> {
        check_name(name)?;
        check_color(color)?;
        let id = Uuid::new_v4();
        let tx = self.begin()?;
        let parent = parent.map(|id| live(&tx, id, Some(Kind::Folder))).transpose()?;
        tx.execute(
            "INSERT INTO shelf (id, kind, name, color, parent, created, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![id, kind as i64, name, color, parent, now() as i64],
        )?;
        add_pages(&tx, tx.last_insert_rowid(), Place::End, pages)?;
        tx.commit()?;
        Ok(id)
    }

    fn rename(&mut self, id: Uuid, name: &str) -> Result<()> {
        check_name(name)?;
        self.set(id, "UPDATE shelf SET name = ?2 WHERE num = ?1", Some(name))
    }

    fn recolor(&mut self, id: Uuid, color: Option<&str>) -> Result<()> {
        check_color(color)?;
        self.set(id, "UPDATE shelf SET color = ?2 WHERE num = ?1", color)
    }

    fn set(&mut self, id: Uuid, sql: &str, value: Option<&str>) -> Result<()> {
        let tx = self.begin()?;
        let num = live(&tx, id, None)?;
        tx.execute(sql, params![num, value])?;
        // The device's clock may have been set back, but the listing must still show a
        // later time. It shows the newest page's time if that is larger, so go past both.
        // It stops at the largest number the format allows, which no real clock reaches.
        let shown: i64 =
            tx.query_row(&format!("SELECT {SHOWN_CHANGED} FROM shelf s WHERE s.num = ?1"), [num], |row| row.get(0))?;
        let changed = (shown + 1).max(now() as i64).min(LARGEST_NUMBER as i64);
        tx.execute("UPDATE shelf SET changed = ?2 WHERE num = ?1", params![num, changed])?;
        Ok(tx.commit()?)
    }

    fn move_to(&mut self, ids: &[Uuid], parent: Option<Uuid>) -> Result<()> {
        let tx = self.begin()?;
        let folder = parent.map(|id| live(&tx, id, Some(Kind::Folder))).transpose()?;
        let ids = outermost(&tx, ids)?;
        let above = folder.map_or(Ok(vec![]), |folder| path(&tx, folder))?;
        for (id, num) in ids {
            if above.iter().any(|step| step.num == num) {
                return Err(Error::IntoItself(id));
            }
            tx.execute("UPDATE shelf SET parent = ?2 WHERE num = ?1", params![num, folder])?;
        }
        Ok(tx.commit()?)
    }

    fn delete(&mut self, ids: &[Uuid]) -> Result<()> {
        let tx = self.begin()?;
        for (_, num) in outermost(&tx, ids)? {
            tx.execute("UPDATE shelf SET deleted = ?2 WHERE num = ?1", params![num, now() as i64])?;
        }
        Ok(tx.commit()?)
    }

    fn restore(&mut self, ids: &[Uuid]) -> Result<()> {
        let tx = self.begin()?;
        let mut nums = vec![];
        for &id in ids {
            let num = find(&tx, id)?.num;
            nums.push((path(&tx, num)?.len(), num));
        }
        // Outer folders first, so that a folder and something in it come back together.
        nums.sort();
        for (_, num) in nums {
            tx.execute("UPDATE shelf SET deleted = NULL WHERE num = ?1", [num])?;
            if path(&tx, num)?.iter().any(|step| step.deleted) {
                tx.execute("UPDATE shelf SET parent = NULL WHERE num = ?1", [num])?;
            }
        }
        Ok(tx.commit()?)
    }

    fn pages(&self, notebook: Uuid, deleted: bool) -> Result<Vec<PageListing>> {
        let tx = self.db.unchecked_transaction()?;
        let notebook = find(&tx, notebook)?.expect(Kind::Notebook)?;
        let mut rows = tx.prepare_cached(
            "SELECT id, changed FROM page WHERE notebook = ?1 AND (deleted IS NOT NULL) = ?2 ORDER BY place",
        )?;
        let read = |row: &Row| Ok(PageListing { id: row.get(0)?, changed: row.get::<_, i64>(1)? as u64, damage: None });
        Ok(rows.query_map(params![notebook, deleted], read)?.collect::<rusqlite::Result<_>>()?)
    }

    fn add_pages(&mut self, notebook: Uuid, place: Place, pages: &[Page]) -> Result<()> {
        let tx = self.begin()?;
        let notebook = live(&tx, notebook, Some(Kind::Notebook))?;
        add_pages(&tx, notebook, place, pages)?;
        Ok(tx.commit()?)
    }

    fn move_pages(&mut self, pages: &[Uuid], notebook: Uuid, place: Place) -> Result<()> {
        if matches!(place, Place::After(id) if pages.contains(&id)) {
            return Err(Error::Broken("pages can't go after a page that is moving too".into()));
        }
        let tx = self.begin()?;
        let notebook = live(&tx, notebook, Some(Kind::Notebook))?;
        let rooms = Order::of_pages(&tx, notebook).make_rooms(place, pages.len(), Error::NoSuchPage)?;
        for (&id, room) in pages.iter().zip(rooms) {
            live_page(&tx, id)?;
            tx.execute("UPDATE page SET notebook = ?2, place = ?3 WHERE id = ?1", params![id, notebook, room])?;
        }
        Ok(tx.commit()?)
    }

    fn delete_pages(&mut self, pages: &[Uuid]) -> Result<()> {
        let tx = self.begin()?;
        // Checked first, so that naming a page twice does no harm.
        for &id in pages {
            live_page(&tx, id)?;
        }
        for &id in pages {
            tx.execute("UPDATE page SET deleted = ?2 WHERE id = ?1", params![id, now() as i64])?;
        }
        Ok(tx.commit()?)
    }

    fn restore_pages(&mut self, pages: &[Uuid]) -> Result<()> {
        let tx = self.begin()?;
        for &id in pages {
            if tx.execute("UPDATE page SET deleted = NULL WHERE id = ?1", [id])? == 0 {
                return Err(Error::NoSuchPage(id));
            }
            live_page(&tx, id)?;
        }
        Ok(tx.commit()?)
    }
}

/// One step on the way from a folder or notebook up to the home page.
struct Step {
    num: i64,
    kind: i64,
    id: Uuid,
    deleted: bool,
}

impl Step {
    fn expect(self, kind: Kind) -> Result<i64> {
        if self.kind == kind as i64 { Ok(self.num) } else { Err(Error::WrongKind(self.id)) }
    }
}

fn read_step(row: &Row) -> rusqlite::Result<Step> {
    Ok(Step { num: row.get(0)?, kind: row.get(1)?, id: row.get(2)?, deleted: row.get(3)? })
}

fn find(db: &Connection, id: Uuid) -> Result<Step> {
    let mut find = db.prepare_cached("SELECT num, kind, id, deleted IS NOT NULL FROM shelf WHERE id = ?1")?;
    find.query_row([id], read_step).optional()?.ok_or(Error::NotInLibrary(id))
}

/// This folder or notebook, then every folder around it.
fn path(db: &Connection, num: i64) -> Result<Vec<Step>> {
    // UNION, not UNION ALL, so that a damaged library with a loop can't hang.
    let mut rows = db.prepare_cached(
        "WITH RECURSIVE up (num, kind, id, deleted, parent) AS (
            SELECT num, kind, id, deleted IS NOT NULL, parent FROM shelf WHERE num = ?1
            UNION
            SELECT s.num, s.kind, s.id, s.deleted IS NOT NULL, s.parent FROM shelf s JOIN up ON s.num = up.parent
        ) SELECT num, kind, id, deleted FROM up",
    )?;
    Ok(rows.query_map([num], read_step)?.collect::<rusqlite::Result<_>>()?)
}

/// Finds something that can be changed: neither it nor a folder around it is deleted.
fn live(db: &Connection, id: Uuid, kind: Option<Kind>) -> Result<i64> {
    let found = find(db, id)?;
    let num = found.num;
    if let Some(kind) = kind {
        found.expect(kind)?;
    }
    match path(db, num)?.iter().find(|step| step.deleted) {
        Some(step) => Err(Error::Deleted(step.id)),
        None => Ok(num),
    }
}

/// Checks that these can be changed, and leaves out any that are inside another one.
fn outermost(db: &Connection, ids: &[Uuid]) -> Result<Vec<(Uuid, i64)>> {
    let mut found = vec![];
    for &id in ids {
        let num = live(db, id, None)?;
        if !path(db, num)?.iter().skip(1).any(|folder| ids.contains(&folder.id)) {
            found.push((id, num));
        }
    }
    Ok(found)
}

fn live_page(db: &Connection, id: Uuid) -> Result<()> {
    let (notebook, deleted): (Uuid, bool) = db
        .prepare_cached(
            "SELECT shelf.id, page.deleted IS NOT NULL FROM page JOIN shelf ON shelf.num = notebook WHERE page.id = ?1",
        )?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?
        .ok_or(Error::NoSuchPage(id))?;
    if deleted {
        return Err(Error::Deleted(id));
    }
    live(db, notebook, None).map(|_| ())
}

fn add_pages(db: &Connection, notebook: i64, place: Place, pages: &[Page]) -> Result<()> {
    let rooms = Order::of_pages(db, notebook).make_rooms(place, pages.len(), Error::NoSuchPage)?;
    for (page, room) in pages.iter().zip(rooms) {
        insert_page(db, notebook, room, page)?;
    }
    Ok(())
}

fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() { Err(Error::Broken("a name can't be empty".into())) } else { Ok(()) }
}

fn check_color(color: Option<&str>) -> Result<()> {
    match color {
        Some(color) if !is_color(color) => Err(Error::Broken(format!("color {color} is not #rrggbbaa"))),
        _ => Ok(()),
    }
}
