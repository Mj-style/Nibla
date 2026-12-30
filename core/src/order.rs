//! Keeps rows in the order the writer put them in: entries on a page, and pages
//! in a notebook. Each row has a `place` number, with gaps left between them.

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params};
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

/// How many rows to look at on each side of a row that is written. SQLite keeps rows in
/// blocks, and writing one may also rearrange the block next to it. No block holds more.
const NEARBY: i64 = 150;

/// Room left before a new row's number when a number nearby is damaged. The right number of
/// the damaged row may still be in an index, and it must not go to other ink.
const JUMP: i64 = 1 << 20;

/// The numbers of the rows that lie next to each other in the file, in the order they lie
/// there. These are the numbers that SQLite calls `rowid`, not places.
///
/// SQLite finds a row by halving: it compares numbers, and trusts that they go up. If damage
/// changed one of them, adding or erasing a row changes which ones it compares, and that can
/// hide a good row. So look at the numbers before writing.
pub(crate) struct Nearby(Vec<i64>);

impl Nearby {
    pub fn around(db: &Connection, row: i64) -> rusqlite::Result<Nearby> {
        let mut numbers =
            read_numbers(db, "SELECT rowid FROM entry WHERE rowid < ?1 ORDER BY rowid DESC LIMIT ?2", row)?;
        numbers.reverse();
        numbers.extend(read_numbers(db, "SELECT rowid FROM entry WHERE rowid >= ?1 ORDER BY rowid LIMIT ?2", row)?);
        Ok(Nearby(numbers))
    }

    fn at_the_end(db: &Connection, table: &str) -> rusqlite::Result<Nearby> {
        let sql = format!("SELECT rowid FROM {table} WHERE ?1 = 0 ORDER BY rowid DESC LIMIT ?2");
        let mut numbers = read_numbers(db, &sql, 0)?;
        numbers.reverse();
        Ok(Nearby(numbers))
    }

    fn at_the_start(db: &Connection, table: &str) -> rusqlite::Result<Nearby> {
        let sql = format!("SELECT rowid FROM {table} WHERE ?1 = 0 ORDER BY rowid LIMIT ?2");
        Ok(Nearby(read_numbers(db, &sql, 0)?))
    }

    pub fn is_in_order(&self) -> bool {
        self.0.windows(2).all(|pair| pair[0] < pair[1])
    }

    /// True if a new row with this number would be the last one.
    pub fn is_before(&self, number: i64) -> bool {
        self.0.last().is_none_or(|last| *last < number)
    }

    /// What SQLite finds now under each of these numbers, except under `written`.
    pub fn look_up(&self, db: &Connection, written: i64) -> rusqlite::Result<Vec<Option<[Value; 4]>>> {
        let mut find = db.prepare_cached("SELECT page, list, place, id FROM entry WHERE rowid = ?1")?;
        let mut found = vec![];
        for number in &self.0 {
            if *number == written {
                continue;
            }
            let read = |row: &Row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?]);
            found.push(find.query_row([number], read).optional()?);
        }
        Ok(found)
    }
}

fn read_numbers(db: &Connection, sql: &str, from: i64) -> rusqlite::Result<Vec<i64>> {
    let mut find = db.prepare_cached(sql)?;
    let mut rows = find.query([from, NEARBY])?;
    let mut numbers = vec![];
    while let Some(row) = rows.next()? {
        numbers.push(row.get(0)?);
    }
    Ok(numbers)
}

/// A number for a new row, and the rows that will be next to it.
///
/// Left to itself, SQLite takes the number after the last one. If that last one is damaged,
/// new ink could get a number that is already in use. So this only goes to an end of the
/// table where the numbers are in order, if there is one. The start is as good as the end,
/// because nothing depends on a row's number: the order on a page comes from `place`.
pub(crate) fn new_number(db: &Connection, table: &str, prefer_start: bool) -> rusqlite::Result<(Option<i64>, Nearby)> {
    let at_end = Nearby::at_the_end(db, table)?;
    let end_is_fine = at_end.is_in_order();
    if end_is_fine && !prefer_start {
        let number = at_end.0.last().unwrap_or(&0).checked_add(1);
        // Only damage can use up the largest number there is.
        if number.is_some() {
            return Ok((number, at_end));
        }
    }
    let at_start = Nearby::at_the_start(db, table)?;
    if at_start.is_in_order() || prefer_start {
        let number = at_start.0.iter().min().unwrap_or(&0).checked_sub(JUMP);
        return Ok((number, at_start));
    }
    let number = at_end.0.iter().max().unwrap_or(&0).checked_add(JUMP);
    Ok((number, at_end))
}
