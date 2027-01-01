//! Folders and notebooks, and which pages are in them.
//!
//! Deleting only marks something as deleted, so everything can be brought back.
//! What's inside a deleted folder isn't marked: it's out of sight because the folder is.
//!
//! When the disk damages the file, listing still shows everything that any copy of it knows:
//! the table, or one of its indexes. What is damaged is shown with a mark, and the rest as
//! before. Listing never writes. Edits don't follow this rule yet, so they can still fail.

use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use crate::ink::is_color;
use crate::order::Order;
use crate::page::{self, LARGEST_NUMBER, Page, Place, now};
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
    /// nobody thinks it has vanished, and what it holds can still be listed too.
    ///
    /// Then a name that can't be read is empty, and a date that can't be read is 0. `changed` and
    /// `pages` count only what can be read. If the two records of which folder it's in don't
    /// agree, it's listed in both. If it was in no folder that exists, it's on the home page. An
    /// id that can't be read is replaced by one that only works for listing, until the damage is
    /// repaired.
    ///
    /// A deleted folder or notebook whose deletion date can't be read or trusted is listed where it
    /// was, not with the deleted ones, and this says what is wrong with it. Nothing else knows that
    /// it was deleted, and showing it is safer than hiding a healthy one. Changes to it may be refused
    /// with [`Error::Deleted`] until it is restored. In the same way, something whose folder is
    /// unclear is also on the home page if it would only be in a deleted folder.
    ///
    /// `None` doesn't promise that all is well. A changed letter in a name can't be noticed. For a
    /// notebook, damage to one of its pages is often only said in [`PageListing::damage`], and
    /// `pages` can then be wrong too. If both indexes that know a notebook's pages are damaged at
    /// that notebook, some of its pages can be missing, and nothing says so.
    pub damage: Option<String>,
}

/// One page in a notebook's list of pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageListing {
    pub id: Uuid,
    /// If this has changed, a saved thumbnail is out of date.
    pub changed: u64,
    /// Says what is wrong if the page's own row is damaged, or what an index says about the page.
    /// It is still listed, in its place as far as that can be told. A date that can't be read is
    /// 0. If no id can be read, it has one that doesn't open. If it's unclear whether the page was
    /// deleted, it's listed with the others, not with the deleted ones.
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
    ///
    /// This reads every folder and notebook, as [`Library::contents`] does, so it takes longer in
    /// a big library (16 ms with 10,000 notebooks on a laptop). Don't call it for each one in turn.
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

impl Store {
    fn begin(&mut self) -> Result<Transaction<'_>> {
        Ok(self.db.transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    fn contents(&self, folder: Option<Uuid>) -> Result<Vec<Listing>> {
        let tx = self.db.unchecked_transaction()?;
        let shelves = Shelves::read(&tx)?;
        let place = match folder {
            Some(id) => Some(shelves.open_folder(id)?),
            None => None,
        };
        let mut found = vec![];
        for shelf in &shelves.all {
            if shelf.deleted.is_none() && shelf.places.contains(&place) {
                found.push(shelf);
            }
        }
        found.sort_by(|one, other| compare_names(&one.name, &other.name).then(one.num.cmp(&other.num)));
        let mut listings = vec![];
        for shelf in found {
            listings.push(shelves.listing(shelf, place)?);
        }
        Ok(listings)
    }

    fn listing(&self, id: Uuid) -> Result<Listing> {
        let tx = self.db.unchecked_transaction()?;
        let shelves = Shelves::read(&tx)?;
        let shelf = shelves.find(id)?;
        shelves.listing(shelf, shelf.places[0])
    }

    fn deleted(&self) -> Result<Vec<Listing>> {
        let tx = self.db.unchecked_transaction()?;
        let shelves = Shelves::read(&tx)?;
        let mut found = vec![];
        for shelf in &shelves.all {
            if shelf.deleted.is_some() {
                found.push(shelf);
            }
        }
        found.sort_by_key(|shelf| std::cmp::Reverse((shelf.deleted, shelf.num)));
        let mut listings = vec![];
        for shelf in found {
            listings.push(shelves.listing(shelf, shelf.places[0])?);
        }
        Ok(listings)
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
        let num = match find_healthy_notebook(&tx, notebook)? {
            Some(num) => num,
            None => {
                let shelves = Shelves::read(&tx)?;
                let shelf = shelves.find(notebook)?;
                if shelf.kind != Kind::Notebook {
                    return Err(Error::WrongKind(notebook));
                }
                shelf.num
            }
        };
        if let Some(pages) = healthy_pages(&tx, num, deleted)? {
            return Ok(pages);
        }
        let mut pages = vec![];
        for page in read_every_page(&tx)?.remove(&num).unwrap_or_default() {
            if page.is_deleted == deleted {
                pages.push(page.listing);
            }
        }
        Ok(pages)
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

/// A value as it is stored. `None` if it can't be read.
type Cell = Option<Value>;

/// The columns of a folder or notebook, in the order that `read_shelves` expects.
const SHELF: [&str; 8] = ["id", "kind", "name", "color", "parent", "created", "changed", "deleted"];

/// The columns of a page, in the order that `read_every_page` expects. The page's own fields can
/// be long, so only their type is read. The last one only fills up the array.
const PAGE: [&str; 8] = ["id", "notebook", "place", "deleted", "version", "changed", "typeof(head)", "NULL"];

/// An index, which is a second copy of some columns.
struct IndexPlan {
    name: &'static str,
    /// Its columns, in its own order. Unused ones are NULL.
    keys: [&'static str; 3],
    /// Where those columns are in the row.
    columns: &'static [usize],
}

impl IndexPlan {
    /// How many of its columns say the same in this line and this row.
    fn count_same(&self, line: &Stored<3>, row: &Stored<8>) -> usize {
        let mut count = 0;
        for (i, column) in self.columns.iter().enumerate() {
            if line.cell(i).is_some() && line.cell(i) == row.cell(*column) {
                count += 1;
            }
        }
        count
    }

    fn is_same(&self, line: &Stored<3>, row: &Stored<8>) -> bool {
        self.count_same(line, row) == self.columns.len()
    }
}

/// The first one is always the index on ids.
const SHELF_INDEXES: [IndexPlan; 2] = [
    IndexPlan { name: "sqlite_autoindex_shelf_1", keys: ["id", "NULL", "NULL"], columns: &[0] },
    IndexPlan { name: "shelf_parent", keys: ["parent", "NULL", "NULL"], columns: &[4] },
];

const PAGE_INDEXES: [IndexPlan; 3] = [
    IndexPlan { name: "sqlite_autoindex_page_1", keys: ["id", "NULL", "NULL"], columns: &[0] },
    IndexPlan { name: "sqlite_autoindex_page_2", keys: ["notebook", "place", "NULL"], columns: &[1, 2] },
    IndexPlan { name: "page_changed", keys: ["notebook", "deleted", "changed"], columns: &[1, 3, 5] },
];

/// One row of a table, or of an index.
struct Stored<const N: usize> {
    num: i64,
    /// The number that the row itself has. It only differs from `num` if it is damaged.
    own_num: i64,
    /// `None` if only an index knows this row.
    cells: Option<[Cell; N]>,
}

impl<const N: usize> Stored<N> {
    fn cell(&self, column: usize) -> Option<&Value> {
        self.cells.as_ref()?[column].as_ref()
    }
}

/// A whole table with its indexes.
struct Copies {
    plans: &'static [IndexPlan],
    rows: Vec<Stored<8>>,
    /// Each is sorted by row number.
    indexes: Vec<Vec<Stored<3>>>,
}

/// Gives `None` if damage stops the reading. An error of the device itself is passed on, because
/// that may work again later.
fn unless_damaged<T>(read: rusqlite::Result<T>) -> Result<Option<T>> {
    match read.map_err(Error::from) {
        Ok(value) => Ok(Some(value)),
        Err(Error::Damaged(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_cell(row: &Row, column: usize) -> rusqlite::Result<Cell> {
    Ok(match row.get_ref(column)? {
        // Damaged text may not be text any more.
        ValueRef::Text(text) => std::str::from_utf8(text).ok().map(|text| Value::Text(text.to_owned())),
        value => Value::try_from(value).ok(),
    })
}

fn read_cells<const N: usize>(row: &Row, first: usize) -> rusqlite::Result<[Cell; N]> {
    let mut cells = [const { None }; N];
    for (i, cell) in cells.iter_mut().enumerate() {
        *cell = read_cell(row, first + i)?;
    }
    Ok(cells)
}

fn is_out_of_memory(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::OutOfMemory)
}

/// The same as `unless_damaged`, for a quick look that has a careful one behind it. That one finds
/// out what a lack of memory means.
fn unless_unusual<T>(read: rusqlite::Result<T>) -> Result<Option<T>> {
    match read {
        Err(error) if is_out_of_memory(&error) => Ok(None),
        read => unless_damaged(read),
    }
}

/// Says whether SQLite can get much more memory than any row here needs.
fn has_memory(db: &Connection) -> bool {
    let read = db.query_row("SELECT zeroblob(1048576)", [], |row| Ok(row.get_ref(0)?.as_blob()?.len()));
    read == Ok(1_048_576)
}

/// Reads rows until the end, or until damage stops it. Says whether it came to the end.
///
/// SQLite also says that it's out of memory if damage makes an entry look 2 GB long, without even
/// asking for memory. So that counts as damage if it stops at the same row twice while there is
/// plenty of memory. Otherwise the device is short of it, and that error is passed on.
fn read_rows<const N: usize>(db: &Connection, sql: &str) -> Result<(Vec<Stored<N>>, bool)> {
    let (found, stopped) = read_rows_once(db, sql)?;
    let Some(error) = stopped else { return Ok((found, true)) };
    if !is_out_of_memory(&error) {
        unless_damaged::<()>(Err(error))?;
        return Ok((found, false));
    }
    if !has_memory(db) {
        return Err(error.into());
    }
    let (again, stopped) = read_rows_once(db, sql)?;
    match stopped {
        None => Ok((again, true)),
        Some(error) if !is_out_of_memory(&error) => {
            unless_damaged::<()>(Err(error))?;
            Ok((again, false))
        }
        Some(_) if again.len() == found.len() && has_memory(db) => Ok((again, false)),
        Some(error) => Err(error.into()),
    }
}

/// Reads rows until the end or the first error, and gives that back too.
fn read_rows_once<const N: usize>(db: &Connection, sql: &str) -> Result<(Vec<Stored<N>>, Option<rusqlite::Error>)> {
    let mut found = vec![];
    let mut query = match db.prepare_cached(sql) {
        Ok(query) => query,
        Err(error) => return Ok((found, Some(error))),
    };
    let mut rows = query.query([])?;
    loop {
        let read = match rows.next() {
            Ok(Some(row)) => row.get(0).and_then(|num| Ok((num, read_cells(row, 1)?))),
            Ok(None) => return Ok((found, None)),
            Err(error) => Err(error),
        };
        match read {
            Ok((num, cells)) => found.push(Stored { num, own_num: num, cells: Some(cells) }),
            Err(error) => return Ok((found, Some(error))),
        }
    }
}

/// Reads an index from the start. If damage stops that, it reads from the end too.
fn read_index(db: &Connection, table: &str, plan: &IndexPlan) -> Result<Vec<Stored<3>>> {
    let mut order = vec![];
    for key in plan.keys {
        if key != "NULL" {
            order.push(key);
        }
    }
    order.push("num");
    let start = format!("SELECT num, {} FROM {table} INDEXED BY {} ORDER BY ", plan.keys.join(", "), plan.name);
    let (mut lines, is_whole) = read_rows(db, &format!("{start}{}", order.join(", ")))?;
    if !is_whole {
        let (others, _) = read_rows(db, &format!("{start}{} DESC", order.join(" DESC, ")))?;
        lines.extend(others);
    }
    lines.sort_by_key(|line| line.num);
    Ok(lines)
}

/// Reads one row by its number, one column at a time if it can't be read whole. `key` is how to
/// look for it.
fn read_one(db: &Connection, table: &str, columns: [&str; 8], key: &str, num: i64) -> Result<Option<[Cell; 8]>> {
    let sql = format!("SELECT {} FROM {table} NOT INDEXED WHERE {key} = ?1", columns.join(", "));
    let read = db.prepare_cached(&sql).and_then(|mut find| find.query_row([num], |row| read_cells(row, 0)).optional());
    if let Some(row) = unless_damaged(read)? {
        return Ok(row);
    }
    let mut cells = [const { None }; 8];
    for (cell, column) in cells.iter_mut().zip(columns) {
        let sql = format!("SELECT {column} FROM {table} NOT INDEXED WHERE {key} = ?1");
        let read = db.prepare_cached(&sql).and_then(|mut find| find.query_row([num], |row| read_cell(row, 0)));
        *cell = unless_damaged(read)?.flatten();
    }
    Ok(Some(cells))
}

fn read_table(db: &Connection, table: &str, columns: [&str; 8]) -> Result<Vec<Stored<8>>> {
    let start = format!("FROM {table} NOT INDEXED ORDER BY num");
    let (mut rows, is_whole) = read_rows(db, &format!("SELECT num, {} {start}", columns.join(", ")))?;
    if is_whole {
        return Ok(rows);
    }
    // The numbers alone can be read past a damaged row.
    let (mut nums, is_whole) = read_rows::<0>(db, &format!("SELECT num {start}"))?;
    if !is_whole {
        nums.extend(read_rows::<0>(db, &format!("SELECT num {start} DESC"))?.0);
    }
    let mut seen = HashSet::new();
    for row in &rows {
        seen.insert(row.num);
    }
    for Stored { num, .. } in nums {
        if !seen.insert(num) {
            continue;
        }
        let mut cells = read_one(db, table, columns, "num", num)?;
        if cells.is_none() {
            // SQLite finds a row by halving, which fails if the numbers are out of order. The
            // plus makes it look at every row instead.
            cells = read_one(db, table, columns, "+num", num)?;
        }
        rows.push(Stored { num, own_num: num, cells: Some(cells.unwrap_or_default()) });
    }
    Ok(rows)
}

/// All lines with this row number.
fn lines_of(index: &[Stored<3>], num: i64) -> &[Stored<3>] {
    let start = index.partition_point(|line| line.num < num);
    let end = index.partition_point(|line| line.num <= num);
    &index[start..end]
}

impl Copies {
    fn read(db: &Connection, table: &str, columns: [&str; 8], plans: &'static [IndexPlan]) -> Result<Copies> {
        let rows = read_table(db, table, columns)?;
        let mut indexes = vec![];
        for plan in plans {
            indexes.push(read_index(db, table, plan)?);
        }
        let mut copies = Copies { plans, rows, indexes };
        if copies.have_same_rows() {
            // Two lines can still have changed places.
            copies.drop_strays();
        } else {
            copies.match_rows(db, table, columns)?;
        }
        Ok(copies)
    }

    fn have_same_rows(&self) -> bool {
        let nums = || self.rows.iter().map(|row| row.num);
        self.rows.is_sorted_by(|one, other| one.num < other.num)
            && self.indexes.iter().all(|index| index.iter().map(|line| line.num).eq(nums()))
    }

    /// Says whether an index other than `skipped` knows this row.
    fn is_indexed(&self, num: i64, skipped: Option<usize>) -> bool {
        let mut others = self.indexes.iter().enumerate().filter(|(i, _)| Some(*i) != skipped);
        others.any(|(_, index)| !lines_of(index, num).is_empty())
    }

    /// Makes a row for everything that only an index knows, after finding out which of those are
    /// only a damaged number of a row that is there.
    fn match_rows(&mut self, db: &Connection, table: &str, columns: [&str; 8]) -> Result<()> {
        // A damaged block can list the same row twice.
        let mut same: HashMap<i64, Vec<Cell>> = HashMap::new();
        let mut counts: HashMap<i64, usize> = HashMap::new();
        for row in std::mem::take(&mut self.rows) {
            let id = row.cell(0).cloned();
            let ids = same.entry(row.num).or_default();
            if !ids.contains(&id) {
                ids.push(id);
                *counts.entry(row.num).or_default() += 1;
                self.rows.push(row);
            }
        }

        // The table may still find a row that can't be reached from either end.
        let mut lost = vec![];
        for index in &self.indexes {
            for line in index {
                if !counts.contains_key(&line.num) {
                    lost.push(line.num);
                }
            }
        }
        lost.sort_unstable();
        lost.dedup();
        for &num in &lost {
            counts.insert(num, 0);
            if let Some(cells) = read_one(db, table, columns, "num", num)? {
                counts.insert(num, 1);
                self.rows.push(Stored { num, own_num: num, cells: Some(cells) });
            }
        }

        // If the number in the row itself is damaged, the indexes have the right one.
        let mut by_id: HashMap<&[u8], i64> = HashMap::new();
        for line in &self.indexes[0] {
            if let Some(Value::Blob(id)) = line.cell(0) {
                by_id.insert(id, line.num);
            }
        }
        let mut renumbered = vec![];
        for (i, row) in self.rows.iter().enumerate() {
            let Some(Value::Blob(id)) = row.cell(0) else { continue };
            let Some(&num) = by_id.get(id.as_slice()) else { continue };
            let is_own_wrong = counts[&row.num] > 1 || !self.is_indexed(row.num, None);
            if counts[&num] == 0 && self.is_indexed(num, Some(0)) && is_own_wrong {
                renumbered.push((i, num));
                counts.insert(num, 1);
            }
        }
        for (i, num) in renumbered {
            self.rows[i].num = num;
        }

        self.drop_strays();

        // If more than the number is damaged in a line, the first column still says which row it
        // may be about: one that is missing in that index.
        for (i, plan) in self.plans.iter().enumerate() {
            let mut missing: Vec<Option<&Value>> = vec![];
            for row in &self.rows {
                if lines_of(&self.indexes[i], row.num).is_empty() {
                    missing.push(row.cell(plan.columns[0]));
                }
            }
            let mut wrong = HashSet::new();
            for line in &self.indexes[i] {
                if counts[&line.num] == 0 && !self.is_indexed(line.num, Some(i)) {
                    let key = line.cell(0);
                    if let Some(found) = missing.iter().position(|other| key.is_some() && *other == key) {
                        missing.swap_remove(found);
                        wrong.insert(line.num);
                    }
                }
            }
            self.indexes[i].retain(|line| !wrong.contains(&line.num));
        }

        for num in lost {
            if counts[&num] == 0 && self.is_indexed(num, None) {
                self.rows.push(Stored { num, own_num: num, cells: None });
            }
        }
        Ok(())
    }

    /// Takes out every line that has the number of one row, but says exactly what another row
    /// says that has no line of its own. It is about that other row, and its number is damaged.
    /// Left in, it would say wrong things about the row whose number it has.
    fn drop_strays(&mut self) {
        for (i, plan) in self.plans.iter().enumerate() {
            let index = &self.indexes[i];
            let mut is_used = vec![false; index.len()];
            let mut without_line = vec![];
            for row in &self.rows {
                let start = index.partition_point(|line| line.num < row.num);
                let mut own = None;
                for (j, line) in lines_of(index, row.num).iter().enumerate() {
                    if own.is_none() && !is_used[start + j] && plan.is_same(line, row) {
                        own = Some(start + j);
                    }
                }
                match own {
                    Some(at) => is_used[at] = true,
                    None => without_line.push(row),
                }
            }
            if without_line.is_empty() {
                continue;
            }

            // By what they say, so that a badly damaged index doesn't take forever.
            let mut unused: HashMap<String, Vec<usize>> = HashMap::new();
            for (at, line) in index.iter().enumerate() {
                if !is_used[at] {
                    let mut key = vec![];
                    for j in 0..plan.columns.len() {
                        key.push(line.cell(j));
                    }
                    unused.entry(format!("{key:?}")).or_default().push(at);
                }
            }
            let mut strays = HashSet::new();
            for row in without_line {
                let mut key = vec![];
                for column in plan.columns {
                    key.push(row.cell(*column));
                }
                // What can't be read proves nothing.
                if key.contains(&None) {
                    continue;
                }
                if let Some(at) = unused.get_mut(&format!("{key:?}")).and_then(|lines| lines.pop()) {
                    strays.insert(at);
                }
            }
            let mut at = 0;
            self.indexes[i].retain(|_| {
                at += 1;
                !strays.contains(&(at - 1))
            });
        }
    }

    /// What an index says about a row. If it has more than one line for it, the one that agrees
    /// with the row in the most columns counts.
    fn line(&self, index: usize, row: &Stored<8>) -> Option<&Stored<3>> {
        let mut best: Option<(usize, &Stored<3>)> = None;
        for line in lines_of(&self.indexes[index], row.num) {
            let count = self.plans[index].count_same(line, row);
            if best.is_none_or(|(most, _)| count > most) {
                best = Some((count, line));
            }
        }
        best.map(|(_, line)| line)
    }
}

/// An id that is made from a row's number, for a row whose own id can't be read. It has the
/// version number 8, so it can't be the same as one that Nibla made for something else.
fn stand_in_id(table: &[u8; 4], num: i64) -> Uuid {
    let num = num.to_be_bytes();
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&num[..4]);
    bytes[8..12].copy_from_slice(table);
    bytes[12..].copy_from_slice(&num[4..]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

fn id_in(cell: Option<&Value>) -> Option<Uuid> {
    match cell {
        Some(Value::Blob(id)) => Uuid::from_slice(id).ok(),
        _ => None,
    }
}

fn number_in(cell: Option<&Value>) -> Option<i64> {
    match cell {
        Some(Value::Integer(number)) => Some(*number),
        _ => None,
    }
}

fn time_in(cell: Option<&Value>) -> Option<u64> {
    number_in(cell).and_then(|time| u64::try_from(time).ok()).filter(|time| *time <= LARGEST_NUMBER)
}

/// The smallest date of a deletion, in milliseconds since 1970. SQLite stores a 0 or a 1 inside the
/// byte that says what a column holds, and "nothing" too, so damage to that one byte can turn
/// "not deleted" into either. No clock gives those.
const FIRST_DELETION: u64 = 2;

/// When something was deleted, with `Some(None)` if it wasn't, and `None` if that can't be read.
fn deletion_in(cell: Option<&Value>) -> Option<Option<u64>> {
    match cell {
        Some(Value::Null) => Some(None),
        other => time_in(other).filter(|time| *time >= FIRST_DELETION).map(Some),
    }
}

/// The folder something is in, with `Some(None)` for the home page, and `None` if it can't be read.
fn place_in(cell: Option<&Value>) -> Option<Option<i64>> {
    match cell {
        Some(Value::Null) => Some(None),
        other => number_in(other).map(Some),
    }
}

fn describe(wrong: &[&str]) -> Option<String> {
    if wrong.is_empty() { None } else { Some(format!("these are damaged: {}", wrong.join(", "))) }
}

/// The order that SQLite calls NOCASE.
fn compare_names(one: &str, other: &str) -> Ordering {
    let small = |name: &str| name.bytes().map(|byte| byte.to_ascii_lowercase()).collect::<Vec<_>>();
    small(one).cmp(&small(other))
}

/// A folder or notebook, with the best that its copies say.
struct Shelf {
    num: i64,
    id: Uuid,
    /// What the row and the index say, which may both be wrong.
    stored_ids: [Option<Uuid>; 2],
    kind: Kind,
    name: String,
    color: Option<String>,
    /// The folders it's listed in. `None` is the home page. There is always at least one, and
    /// more only if it's damaged.
    places: Vec<Option<i64>>,
    created: u64,
    changed: u64,
    deleted: Option<u64>,
    wrong: Vec<&'static str>,
}

/// Every folder and notebook. The whole table is read each time, because one that the disk moved
/// to another folder is only found by looking everywhere.
struct Shelves<'a> {
    db: &'a Connection,
    all: Vec<Shelf>,
    by_num: HashMap<i64, usize>,
    /// Only filled if a notebook's pages are damaged.
    pages: OnceCell<HashMap<i64, Vec<KnownPage>>>,
}

impl<'a> Shelves<'a> {
    fn read(db: &'a Connection) -> Result<Shelves<'a>> {
        let mut shelves = Shelves { db, all: read_shelves(db)?, by_num: HashMap::new(), pages: OnceCell::new() };
        // If two have the same number, the one that can hold something and show it counts.
        let can_show = |shelf: &Shelf| shelf.kind == Kind::Folder && shelf.deleted.is_none();
        for (i, shelf) in shelves.all.iter().enumerate() {
            let known = shelves.by_num.entry(shelf.num).or_insert(i);
            if can_show(shelf) && !can_show(&shelves.all[*known]) {
                *known = i;
            }
        }
        shelves.check_places();
        shelves.show_unclear();
        Ok(shelves)
    }

    fn get(&self, num: i64) -> Option<&Shelf> {
        self.by_num.get(&num).map(|i| &self.all[*i])
    }

    /// Something must be wrong if a shelf isn't in a folder that exists, or is inside itself. It
    /// goes to the home page then, because no one could find it otherwise.
    fn check_places(&mut self) {
        let mut wrong = vec![];
        for (i, shelf) in self.all.iter().enumerate() {
            if shelf.places == [None] {
                continue;
            }
            let mut places = shelf.places.clone();
            places.retain(|place| match place {
                Some(num) => *num != shelf.num && self.get(*num).is_some_and(|folder| folder.kind == Kind::Folder),
                None => true,
            });
            if places.len() < shelf.places.len() || places.is_empty() {
                if places.is_empty() {
                    places.push(None);
                }
                wrong.push((i, places));
            }
        }
        for (i, places) in wrong {
            self.all[i].places = places;
            self.all[i].mark("folder");
        }

        // What is known to lead to the home page.
        let mut fine: HashSet<i64> = HashSet::new();
        let mut looping = vec![];
        for (i, shelf) in self.all.iter().enumerate() {
            // Only a folder can hold something, so only a folder can be inside itself.
            if shelf.kind != Kind::Folder {
                continue;
            }
            let mut seen = HashSet::new();
            let mut next = vec![shelf.num];
            let mut is_fine = false;
            let mut is_inside_itself = false;
            while let Some(num) = next.pop() {
                if fine.contains(&num) {
                    is_fine = true;
                    break;
                }
                if !seen.insert(num) {
                    continue;
                }
                for place in self.get(num).map_or(&[][..], |step| &step.places) {
                    match place {
                        Some(folder) => {
                            is_inside_itself = is_inside_itself || *folder == shelf.num;
                            next.push(*folder);
                        }
                        None => is_fine = true,
                    }
                }
            }
            if is_fine {
                fine.insert(shelf.num);
            } else if is_inside_itself {
                looping.push(i);
            }
        }
        for i in looping {
            self.all[i].places.push(None);
            self.all[i].mark("folder");
        }
    }

    /// A deleted folder hides what is in it. If it's unclear that something is in there, it goes to
    /// the home page too, because it may be healthy and in no other list.
    fn show_unclear(&mut self) {
        for i in 0..self.all.len() {
            let shelf = &self.all[i];
            if shelf.deleted.is_none() && shelf.wrong.contains(&"folder") && self.hidden_by(shelf).is_some() {
                self.all[i].places.push(None);
            }
        }
    }

    fn find(&self, id: Uuid) -> Result<&Shelf> {
        if let Some(shelf) = self.all.iter().find(|shelf| shelf.id == id) {
            return Ok(shelf);
        }
        // The app may still know it by an id that is damaged in one of the copies.
        let mut others = self.all.iter().filter(|shelf| shelf.stored_ids.contains(&Some(id)));
        match (others.next(), others.next()) {
            (Some(shelf), None) => Ok(shelf),
            _ => Err(Error::NotInLibrary(id)),
        }
    }

    /// The number of a folder that can be looked into: neither it nor a folder around it is deleted.
    fn open_folder(&self, id: Uuid) -> Result<i64> {
        let folder = self.find(id)?;
        if folder.kind != Kind::Folder {
            return Err(Error::WrongKind(id));
        }
        match self.hidden_by(folder) {
            Some(id) => Err(Error::Deleted(id)),
            None => Ok(folder.num),
        }
    }

    /// The id of what hides this: itself or a folder around it, if that is deleted. `None` if there
    /// is a way to the home page.
    fn hidden_by(&self, shelf: &Shelf) -> Option<Uuid> {
        let mut deleted = None;
        let mut seen = HashSet::new();
        let mut next = vec![shelf];
        while let Some(shelf) = next.pop() {
            if shelf.deleted.is_some() {
                deleted = deleted.or(Some(shelf.id));
                continue;
            }
            if !seen.insert(shelf.num) {
                continue;
            }
            for place in &shelf.places {
                // No number means the home page, so it isn't hidden.
                let num = (*place)?;
                next.extend(self.get(num));
            }
        }
        deleted
    }

    fn listing(&self, shelf: &Shelf, place: Option<i64>) -> Result<Listing> {
        let mut wrong = shelf.wrong.clone();
        let mut pages = 0;
        let mut changed = shelf.changed;
        if shelf.kind == Kind::Notebook {
            let (count, newest) = match count_pages(self.db, shelf.num)? {
                Some(counted) => counted,
                None => {
                    let (count, newest, is_damaged) = self.count_each_page(shelf.num)?;
                    if is_damaged {
                        wrong.push("pages");
                    }
                    (count, newest)
                }
            };
            pages = count;
            changed = changed.max(newest);
        }
        Ok(Listing {
            id: shelf.id,
            kind: shelf.kind,
            name: shelf.name.clone(),
            color: shelf.color.clone(),
            parent: place.and_then(|num| self.get(num)).map(|folder| folder.id),
            created: shelf.created,
            changed,
            deleted: shelf.deleted,
            pages,
            damage: describe(&wrong),
        })
    }

    /// The same as `count_pages`, but for a notebook with damaged pages. Says too whether any is.
    fn count_each_page(&self, num: i64) -> Result<(u64, u64, bool)> {
        if self.pages.get().is_none() {
            let _ = self.pages.set(read_every_page(self.db)?);
        }
        let (mut count, mut newest, mut is_damaged) = (0, 0, false);
        for page in self.pages.get().and_then(|pages| pages.get(&num)).map_or(&[][..], |pages| pages) {
            is_damaged = is_damaged || page.listing.damage.is_some();
            if !page.is_deleted {
                count += 1;
                newest = newest.max(page.listing.changed);
            }
        }
        Ok((count, newest, is_damaged))
    }
}

impl Shelf {
    fn mark(&mut self, what: &'static str) {
        if !self.wrong.contains(&what) {
            self.wrong.push(what);
        }
    }
}

/// Reads every folder and notebook from the table and both its indexes. Which folders exist isn't
/// checked yet.
fn read_shelves(db: &Connection) -> Result<Vec<Shelf>> {
    let copies = Copies::read(db, "shelf", SHELF, &SHELF_INDEXES)?;
    // What the row says, then what the index says.
    let ids_of = |row: &Stored<8>| [id_in(row.cell(0)), id_in(copies.line(0, row).and_then(|line| line.cell(0)))];
    let places_of =
        |row: &Stored<8>| [place_in(row.cell(4)), place_in(copies.line(1, row).and_then(|line| line.cell(0)))];

    // How many shelves have an id in any copy, and in both.
    let mut claims: HashMap<Uuid, (usize, usize)> = HashMap::new();
    // What holds something, unless the two copies name different folders.
    let mut holders = HashSet::new();
    for row in &copies.rows {
        let [one, other] = ids_of(row);
        if let Some(id) = one {
            let claim = claims.entry(id).or_default();
            claim.0 += 1;
            if one == other {
                claim.1 += 1;
            }
        }
        if let Some(id) = other
            && one != other
        {
            claims.entry(id).or_default().0 += 1;
        }
        let [one, other] = places_of(row);
        if let Some(Some(num)) = one.or(other)
            && (one == other || one.is_none() || other.is_none())
        {
            holders.insert(num);
        }
    }

    let mut shelves = vec![];
    for row in &copies.rows {
        let mut wrong = vec![];
        let stored_ids = ids_of(row);
        let is_id_fine = stored_ids[0] == stored_ids[1] && stored_ids[0].is_some_and(|id| claims[&id].1 == 1);
        let mut id = stored_ids[0].filter(|_| is_id_fine);
        if !is_id_fine {
            wrong.push("id");
            // The index first, because edits look there too.
            for stored in [stored_ids[1], stored_ids[0]].into_iter().flatten() {
                if id.is_none() && claims[&stored].0 == 1 {
                    id = Some(stored);
                }
            }
        }
        if row.num != row.own_num {
            wrong.push("number");
        }

        let stored_kind = match number_in(row.cell(1)) {
            Some(0) => Some(Kind::Folder),
            Some(1) => Some(Kind::Notebook),
            _ => None,
        };
        let holds_shelves = holders.contains(&row.num);
        // Most notebooks hold no folders or notebooks, and then there is nothing to doubt.
        let kind = if stored_kind == Some(Kind::Notebook) && !holds_shelves {
            Kind::Notebook
        } else {
            match (stored_kind, holds_shelves, has_pages(db, row.num)?) {
                (Some(kind), true, true) => kind,
                (_, true, false) => Kind::Folder,
                (_, _, true) => Kind::Notebook,
                (kind, false, false) => kind.unwrap_or(Kind::Notebook),
            }
        };
        if stored_kind != Some(kind) {
            wrong.push("kind");
        }

        let name = match row.cell(2) {
            Some(Value::Text(name)) if !name.trim().is_empty() => name.clone(),
            _ => {
                wrong.push("name");
                String::new()
            }
        };
        let color = match row.cell(3) {
            Some(Value::Null) => None,
            Some(Value::Text(color)) if is_color(color) => Some(color.clone()),
            _ => {
                wrong.push("color");
                None
            }
        };
        let [one, other] = places_of(row);
        if one.is_none() || one != other {
            wrong.push("folder");
        }
        let mut places = vec![];
        for place in [one, other].into_iter().flatten() {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        let [created, changed] = [time_in(row.cell(5)), time_in(row.cell(6))];
        if created.is_none() || changed.is_none() {
            wrong.push("date");
        }
        // No other copy has the deletion date, so the rest of the row has to vouch for it. If the
        // length of a long name is damaged, every later column shows the one before it, and the
        // date of a change looks like that of a deletion. Then the folder holds the color, and the
        // creation date holds the folder, so at least one of these two can't be right.
        let has_slipped = created.is_none() || one.is_none() || (one == Some(None) && matches!(other, Some(Some(_))));
        let mut deleted = deletion_in(row.cell(7));
        if matches!(deleted, Some(Some(_))) && (has_slipped || wrong.len() > 1) {
            deleted = None;
        }
        if deleted.is_none() {
            wrong.push("deletion date");
        }
        shelves.push(Shelf {
            num: row.num,
            id: id.unwrap_or_else(|| stand_in_id(b"shel", row.num)),
            stored_ids,
            kind,
            name,
            color,
            places,
            created: created.unwrap_or(0),
            changed: changed.unwrap_or(0),
            deleted: deleted.flatten(),
            wrong,
        });
    }
    Ok(shelves)
}

/// One damaged index can't make a folder look like a notebook, because both have to know a page.
fn has_pages(db: &Connection, num: i64) -> Result<bool> {
    for sql in [
        "SELECT 1 FROM page INDEXED BY sqlite_autoindex_page_2 WHERE notebook = ?1",
        "SELECT 1 FROM page INDEXED BY page_changed WHERE notebook = ?1",
    ] {
        let read = db.prepare_cached(sql).and_then(|mut find| find.exists([num]));
        if unless_damaged(read)? != Some(true) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The number of a notebook, without reading all the others. `None` if anything looks unusual.
fn find_healthy_notebook(db: &Connection, id: Uuid) -> Result<Option<i64>> {
    // The cross join makes SQLite read the row itself. It would take the id from the index otherwise.
    let sql = "SELECT s.num FROM shelf i INDEXED BY sqlite_autoindex_shelf_1
        CROSS JOIN shelf s NOT INDEXED ON s.num = i.num WHERE i.id = ?1 AND s.id = ?1 AND s.kind = 1";
    let read = db.prepare_cached(sql).and_then(|mut find| find.query_row([id], |row| row.get(0)).optional());
    match unless_unusual(read)?.flatten() {
        Some(num) if has_pages(db, num)? => Ok(Some(num)),
        _ => Ok(None),
    }
}

/// How many pages a notebook has without the deleted ones, and the newest date of those. `None`
/// if the two indexes that know this don't agree, or hold something that can't be right.
fn count_pages(db: &Connection, num: i64) -> Result<Option<(u64, u64)>> {
    let sql = "SELECT count(*), min(changed), max(changed),
            (SELECT count(*) FROM page INDEXED BY page_changed WHERE notebook = ?1 AND deleted BETWEEN ?3 AND ?2),
            (SELECT count(*) FROM page INDEXED BY sqlite_autoindex_page_2 WHERE notebook = ?1)
        FROM page INDEXED BY page_changed WHERE notebook = ?1 AND deleted IS NULL";
    let read = db.prepare_cached(sql).and_then(|mut find| {
        find.query_row(params![num, LARGEST_NUMBER as i64, FIRST_DELETION as i64], |row| {
            let (count, deleted, all): (i64, i64, i64) = (row.get(0)?, row.get(3)?, row.get(4)?);
            let (oldest, newest) = (time_in(read_cell(row, 1)?.as_ref()), time_in(read_cell(row, 2)?.as_ref()));
            let are_dates_fine = count == 0 || (oldest.is_some() && newest.is_some());
            let is_fine = count + deleted == all && are_dates_fine;
            Ok(if is_fine { Some((count as u64, newest.unwrap_or(0))) } else { None })
        })
    });
    Ok(unless_unusual(read)?.flatten())
}

/// The pages of a notebook in order. `None` if anything about any of them looks wrong.
fn healthy_pages(db: &Connection, num: i64, deleted: bool) -> Result<Option<Vec<PageListing>>> {
    // BETWEEN finds two equal ids in the index. With = SQLite would stop at the first.
    let sql = "SELECT p.id, p.changed, p.deleted IS NOT NULL, i.place,
            typeof(p.id) = 'blob' AND length(p.id) = 16 AND p.notebook IS ?1 AND p.place IS i.place
            AND typeof(p.version) = 'integer' AND p.version > 0 AND typeof(p.head) = 'text'
            AND typeof(p.changed) = 'integer' AND p.changed BETWEEN 0 AND ?2
            AND (p.deleted IS NULL OR (typeof(p.deleted) = 'integer' AND p.deleted BETWEEN ?3 AND ?2))
            AND (SELECT count(*) = 1 AND max(x.num) = p.num
                FROM page x INDEXED BY sqlite_autoindex_page_1 WHERE x.id BETWEEN p.id AND p.id)
            AND EXISTS (SELECT 1 FROM page x INDEXED BY page_changed
                WHERE x.notebook = ?1 AND x.deleted IS p.deleted AND x.changed = p.changed AND x.num = p.num)
        FROM page i INDEXED BY sqlite_autoindex_page_2 LEFT JOIN page p NOT INDEXED ON p.num = i.num
        WHERE i.notebook = ?1 ORDER BY i.place";
    let read = |db: &Connection| -> rusqlite::Result<Option<Vec<PageListing>>> {
        let mut pages = vec![];
        let (mut count, mut last_place) = (0, 0);
        let mut find = db.prepare_cached(sql)?;
        let mut rows = find.query(params![num, LARGEST_NUMBER as i64, FIRST_DELETION as i64])?;
        while let Some(row) = rows.next()? {
            let place = number_in(read_cell(row, 3)?.as_ref()).unwrap_or(0);
            // No place is 0 or less, and no two are equal.
            if row.get::<_, Option<bool>>(4)? != Some(true) || place <= last_place {
                return Ok(None);
            }
            last_place = place;
            count += 1;
            if row.get::<_, bool>(2)? == deleted {
                pages.push(PageListing { id: row.get(0)?, changed: row.get::<_, i64>(1)? as u64, damage: None });
            }
        }
        let mut find = db.prepare_cached("SELECT count(*) FROM page INDEXED BY page_changed WHERE notebook = ?1")?;
        let other_count: i64 = find.query_row([num], |row| row.get(0))?;
        Ok(if count == other_count { Some(pages) } else { None })
    };
    Ok(unless_unusual(read(db))?.flatten())
}

/// A page with the best that its copies say.
#[derive(Clone)]
struct KnownPage {
    num: i64,
    place: i64,
    is_deleted: bool,
    listing: PageListing,
}

/// Reads every page of the library from the table and its three indexes, and sorts them into their
/// notebooks. That is slow in a big library, so it's only for a damaged one.
fn read_every_page(db: &Connection) -> Result<HashMap<i64, Vec<KnownPage>>> {
    let copies = Copies::read(db, "page", PAGE, &PAGE_INDEXES)?;
    let ids_of = |row: &Stored<8>| [id_in(row.cell(0)), id_in(copies.line(0, row).and_then(|line| line.cell(0)))];
    let mut counts: HashMap<Uuid, usize> = HashMap::new();
    for row in &copies.rows {
        let [one, other] = ids_of(row);
        if let Some(id) = one
            && one == other
        {
            *counts.entry(id).or_default() += 1;
        }
    }

    let mut notebooks: HashMap<i64, Vec<KnownPage>> = HashMap::new();
    for row in &copies.rows {
        let mut wrong = vec![];
        let by_place = copies.line(1, row);
        let by_date = copies.line(2, row);

        let [one, other] = ids_of(row);
        let is_taken = one.is_some_and(|id| counts.get(&id).is_some_and(|count| *count > 1));
        let id = match one {
            Some(id) if one == other && !is_taken => id,
            _ => {
                wrong.push("id");
                let stored = if is_taken { None } else { other.or(one) };
                // The page's own fields say it too.
                id_in_head(db, row.own_num)?.or(stored).unwrap_or_else(|| stand_in_id(b"page", row.num))
            }
        };
        if row.num != row.own_num {
            wrong.push("number");
        }

        let key = |line: Option<&Stored<3>>, i: usize| line.and_then(|line| line.cell(i)).cloned();
        let votes = [number_in(key(by_place, 0).as_ref()), number_in(key(by_date, 0).as_ref()), number_in(row.cell(1))];
        // Two that agree beat the third. Without that, it's listed in each.
        let mut homes: Vec<i64> = vec![];
        for (i, vote) in votes.iter().enumerate() {
            if let Some(num) = vote
                && votes[i + 1..].contains(vote)
            {
                homes = vec![*num];
                break;
            }
        }
        if homes.is_empty() {
            for num in votes.into_iter().flatten() {
                if !homes.contains(&num) {
                    homes.push(num);
                }
            }
        }
        if votes[0].is_none() || votes[0] != votes[1] || votes[0] != votes[2] {
            wrong.push("notebook");
        }

        let is_place = |place: &i64| *place > 0;
        let places = [number_in(key(by_place, 1).as_ref()), number_in(row.cell(2))].map(|place| place.filter(is_place));
        if places[0].is_none() || places[0] != places[1] {
            wrong.push("place");
        }

        // If it's unclear whether it was deleted, it's better to show it. One copy alone is only
        // believed if everything else in it is right.
        let deletions = [deletion_in(key(by_date, 1).as_ref()), deletion_in(row.cell(3))];
        let is_row_fine = one.is_some()
            && one == other
            && votes[2].is_some()
            && votes[2] == votes[0]
            && places[0].is_some()
            && places[0] == places[1]
            && time_in(row.cell(5)).is_some()
            && number_in(row.cell(4)).is_some_and(|version| version > 0)
            && row.cell(6) == Some(&Value::Text("text".into()));
        let is_line_fine = votes[1].is_some()
            && (votes[1] == votes[0] || votes[1] == votes[2])
            && time_in(key(by_date, 2).as_ref()).is_some()
            && lines_of(&copies.indexes[2], row.num).len() == 1;
        let is_deleted = match deletions {
            [Some(Some(_)), Some(Some(_))] => true,
            [None, Some(Some(_))] => is_row_fine,
            [Some(Some(_)), None] => is_line_fine,
            _ => false,
        };
        if deletions[0].is_none() || deletions[0] != deletions[1] {
            wrong.push("deletion date");
        }
        // The row first, because opening the page shows that one.
        let dates = [time_in(row.cell(5)), time_in(key(by_date, 2).as_ref())];
        if dates[0].is_none() || dates[0] != dates[1] {
            wrong.push("date");
        }
        if number_in(row.cell(4)).is_none_or(|version| version < 1) {
            wrong.push("version");
        }
        if row.cell(6) != Some(&Value::Text("text".into())) {
            wrong.push("own fields");
        }

        let listing = PageListing { id, changed: dates[0].or(dates[1]).unwrap_or(0), damage: describe(&wrong) };
        let place = places[0].or(places[1]).unwrap_or(i64::MAX);
        for home in homes {
            let page = KnownPage { num: row.num, place, is_deleted, listing: listing.clone() };
            notebooks.entry(home).or_default().push(page);
        }
    }
    for pages in notebooks.values_mut() {
        pages.sort_by_key(|page| (page.place, page.num));
    }
    Ok(notebooks)
}

/// The id that a page's own fields say it has.
fn id_in_head(db: &Connection, num: i64) -> Result<Option<Uuid>> {
    let read = db
        .prepare_cached("SELECT head FROM page NOT INDEXED WHERE num = ?1")
        .and_then(|mut find| find.query_row([num], |row| read_cell(row, 0)).optional());
    let Some(Some(Some(Value::Text(head)))) = unless_damaged(read)? else { return Ok(None) };
    let fields = page::fields(&head).unwrap_or_default();
    Ok(fields.get("id").and_then(|id| Uuid::parse_str(id.trim_matches('"')).ok()))
}
