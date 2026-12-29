//! Keeps rows in the order the writer put them in: entries on a page, and pages
//! in a notebook. Each row has a `place` number, with gaps left between them.

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::Error;
use crate::page::{List, Place};
use crate::store::Attempt;

/// Room left between neighbors, so a row can go between two others without
/// moving them. 2^32 still allows two billion rows.
pub(crate) const GAP: i64 = 1 << 32;

/// One ordered group of rows.
pub(crate) struct Order<'a> {
    db: &'a Connection,
    table: &'static str,
    /// Picks out the group, using `group` as ?1 and ?2.
    scope: &'static str,
    group: [i64; 2],
}

impl<'a> Order<'a> {
    pub fn of_entries(db: &'a Connection, page: i64, list: List) -> Self {
        Order { db, table: "entry", scope: "page = ?1 AND list = ?2", group: [page, list as i64] }
    }

    pub fn of_pages(db: &'a Connection, notebook: i64) -> Self {
        Order { db, table: "page", scope: "notebook = ?1 AND ?2 = 0", group: [notebook, 0] }
    }

    /// Reads only the index, so damage to the rest of the row doesn't matter.
    pub fn has(&self, id: Uuid) -> Attempt<bool> {
        let Order { table, scope, group: [a, b], .. } = self;
        let mut find = self.db.prepare_cached(&format!("SELECT 1 FROM {table} WHERE {scope} AND id = ?3"))?;
        Ok(find.exists(params![a, b, id])?)
    }

    fn place_of(&self, id: Uuid) -> Attempt<Option<i64>> {
        let Order { table, scope, group: [a, b], .. } = self;
        let mut find = self.db.prepare_cached(&format!("SELECT place FROM {table} WHERE {scope} AND id = ?3"))?;
        Ok(find.query_row(params![a, b, id], |row| row.get(0)).optional()?)
    }

    /// Finds a free number for one row. `missing` makes the error if `place` names a row that isn't here.
    pub fn make_room(&self, place: Place, missing: fn(Uuid) -> Error) -> Attempt<i64> {
        Ok(self.make_rooms(place, 1, missing)?[0])
    }

    /// Finds free numbers for several rows in a row. They're spread evenly over the
    /// gap, so a big move renumbers the group once at most.
    pub fn make_rooms(&self, place: Place, count: usize, missing: fn(Uuid) -> Error) -> Attempt<Vec<i64>> {
        if let Some(free) = self.free_places(place, count, missing)? {
            return Ok(free);
        }
        // Too few numbers are left in between, so space everything out again. The places
        // go negative first, because no two rows may share one at any moment.
        let Order { table, scope, group, .. } = self;
        self.db.execute(&format!("UPDATE {table} SET place = -place WHERE {scope}"), *group)?;
        let mut rows = self.db.prepare(&format!("SELECT rowid FROM {table} WHERE {scope} ORDER BY place DESC"))?;
        let rows: Vec<i64> = rows.query_map(*group, |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut update = self.db.prepare_cached(&format!("UPDATE {table} SET place = ?2 WHERE rowid = ?1"))?;
        for (i, row) in rows.iter().enumerate() {
            update.execute([*row, (i as i64 + 1) * GAP])?;
        }
        let free = self.free_places(place, count, missing)?;
        Ok(free.ok_or_else(|| Error::Broken("there is no room left".into()))?)
    }

    /// A free number after every other row, found without moving or reading any of them.
    /// For when damage gets in the way of `make_room`. `None` if the last number is taken.
    pub fn end(&self) -> Attempt<Option<i64>> {
        Ok(self.last()?.checked_add(GAP))
    }

    /// The largest number in use, or 0. Damage can turn a number into text, which SQLite
    /// sorts after every number, so only real numbers count.
    fn last(&self) -> Attempt<i64> {
        let Order { table, scope, group, .. } = self;
        let sql = format!("SELECT coalesce(max(place), 0) FROM {table} WHERE {scope} AND typeof(place) = 'integer'");
        Ok(self.db.prepare_cached(&sql)?.query_row(*group, |row| row.get(0))?)
    }

    fn free_places(&self, place: Place, count: usize, missing: fn(Uuid) -> Error) -> Attempt<Option<Vec<i64>>> {
        let Order { table, scope, group: [a, b], .. } = self;
        let before = match place {
            Place::Start => 0,
            Place::After(id) => self.place_of(id)?.ok_or_else(|| missing(id))?,
            Place::End => self.last()?,
        };
        let after: Option<i64> = self
            .db
            .prepare_cached(&format!(
                "SELECT min(place) FROM {table} WHERE {scope} AND place > ?3 AND typeof(place) = 'integer'"
            ))?
            .query_row([*a, *b, before], |row| row.get(0))?;
        let count = count as i64;
        let step = match after {
            // Damaged numbers can be too far apart to subtract. Then the rows are spaced out again.
            Some(after) => after.checked_sub(before).unwrap_or(0) / (count + 1),
            None => GAP,
        };
        let last = step.checked_mul(count).and_then(|all| all.checked_add(before));
        Ok(last.filter(|_| step > 0).map(|_| (1..=count).map(|i| before + i * step).collect()))
    }
}
