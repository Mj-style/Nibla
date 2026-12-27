//! Keeps rows in the order the writer put them in: entries on a page, and pages
//! in a notebook. Each row has a `place` number, with gaps left between them.

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::page::{List, Place};
use crate::{Error, Result};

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

    pub fn place_of(&self, id: Uuid) -> Result<Option<i64>> {
        let Order { table, scope, group: [a, b], .. } = self;
        let mut find = self.db.prepare_cached(&format!("SELECT place FROM {table} WHERE {scope} AND id = ?3"))?;
        Ok(find.query_row(params![a, b, id], |row| row.get(0)).optional()?)
    }

    /// Finds a free number for a row. `missing` makes the error if `place` names a row that isn't here.
    pub fn make_room(&self, place: Place, missing: fn(Uuid) -> Error) -> Result<i64> {
        if let Some(free) = self.free_place(place, missing)? {
            return Ok(free);
        }
        // No number is left in between, so space everything out again. The places go
        // negative first, because no two rows may share one at any moment.
        let Order { table, scope, group, .. } = self;
        self.db.execute(&format!("UPDATE {table} SET place = -place WHERE {scope}"), *group)?;
        let mut rows = self.db.prepare(&format!("SELECT rowid FROM {table} WHERE {scope} ORDER BY place DESC"))?;
        let rows: Vec<i64> = rows.query_map(*group, |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut update = self.db.prepare_cached(&format!("UPDATE {table} SET place = ?2 WHERE rowid = ?1"))?;
        for (i, row) in rows.iter().enumerate() {
            update.execute([*row, (i as i64 + 1) * GAP])?;
        }
        self.free_place(place, missing)?.ok_or_else(|| Error::Broken("there is no room left".into()))
    }

    fn free_place(&self, place: Place, missing: fn(Uuid) -> Error) -> Result<Option<i64>> {
        let Order { table, scope, group: [a, b], .. } = self;
        let before = match place {
            Place::Start => 0,
            Place::After(id) => self.place_of(id)?.ok_or_else(|| missing(id))?,
            Place::End => self
                .db
                .prepare_cached(&format!("SELECT coalesce(max(place), 0) FROM {table} WHERE {scope}"))?
                .query_row([*a, *b], |row| row.get(0))?,
        };
        let after: Option<i64> = self
            .db
            .prepare_cached(&format!("SELECT min(place) FROM {table} WHERE {scope} AND place > ?3"))?
            .query_row([*a, *b, before], |row| row.get(0))?;
        Ok(match after {
            Some(after) => Some(before + (after - before) / 2).filter(|middle| *middle > before),
            None => before.checked_add(GAP),
        })
    }
}
