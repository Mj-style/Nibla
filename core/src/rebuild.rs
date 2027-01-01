//! Builds a library with a damaged index anew, from its rows alone.
//!
//! While the app runs, `store` only leaves a note about each page whose damage may be in one of
//! SQLite's indexes. The next time the library opens, `rebuild_if_noted` copies all rows into a new
//! file, which makes new indexes. The new file takes the library's place, and the old one is kept.
//!
//! New indexes always agree with their rows, so a rebuild also takes away what shows that a row is
//! wrong, gone, or back from being undone. So the old indexes are asked about the rows first, and
//! not hearing something never counts as a yes:
//!
//! 1. For each table, one old index must know exactly the rows that the table has, no more and no
//!    less. If none does, a row may have vanished or come back.
//! 2. Where an index says something else than a row, the row must be shown to be right.
//! 3. Where an index can't say anything about a row, its values must be confirmed by another index,
//!    or at least be possible and hide nothing.
//!
//! If one of these fails, the rebuild is refused for good. Nothing changes, and the damaged pages
//! keep saying that they are damaged.
//!
//! What can still go wrong: if a row and the index that knew its place are damaged at the same spot,
//! a stroke can end up in front of or behind others that were in the same unread block, which holds
//! about 200 of them. The same goes for the order of a notebook's pages. In the same way, a folder or
//! notebook can end up in another folder that can be seen or get another id, and a page can show
//! another date. Names and colors are in no index, so nothing can tell if those changed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OptionalExtension};
use uuid::Uuid;

use crate::store::{
    APPLICATION_ID, LIBRARY, UPGRADES, bytes_of, may_be_an_index, or_damage, read_entry, read_page, wait_for_the_disk,
};
use crate::{Error, Result, page};

/// The file that remembers damaged pages until the library opens again. It isn't in the database,
/// because nothing may be written to a damaged page's blocks.
const NOTE: &str = "library.damage";

/// What the names of unfinished files start with, such as half of a rebuilt library.
const UNFINISHED: &str = "library.rebuild-";

/// How often a rebuild is started for the same page. If the app is killed each time, it must still
/// open some day. After that the page can only be read, until a page that has tries left is noted.
const TRIES: u32 = 3;

/// Room that must be left on the device after a rebuild, in bytes.
const SPARE_ROOM: u64 = 16 << 20;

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

/// The damaged pages that the note names, and how many rebuilds were started for each. It has one
/// page on each line. A line that can't be read is left out, and then the page is noted again
/// when it's opened.
pub(crate) fn read_note(folder: &Path) -> Vec<(Uuid, u32)> {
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

pub(crate) fn write_note(folder: &Path, noted: &[(Uuid, u32)]) -> Result<()> {
    let mut text = String::new();
    for (page, tries) in noted {
        text.push_str(&format!("{page} {tries}\n"));
    }
    // Under another name first, because an app that is killed while it writes would leave an empty
    // note. If this name is left behind, it's removed like any other unfinished file.
    let unfinished = Unfinished(folder.join(format!("{UNFINISHED}note")));
    std::fs::write(&unfinished.0, text)?;
    Ok(std::fs::rename(&unfinished.0, folder.join(NOTE))?)
}

/// Rebuilds the library if a page was noted as damaged. Nothing may have it open yet.
///
/// It gives back the noted pages. Nothing that goes wrong here stops the library from opening:
/// then it is as it was, and the damaged pages still say so.
pub(crate) fn rebuild_if_noted(folder: &Path) -> Vec<(Uuid, u32)> {
    let noted = read_note(folder);
    if noted.is_empty() {
        return noted;
    }
    // A killed app may have left some. They are only ever copies.
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_name().to_string_lossy().starts_with(UNFINISHED) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    if noted.iter().all(|(_, tries)| *tries >= TRIES) {
        return noted;
    }
    // Without enough room it isn't started at all, so this is no try either.
    if !has_room(folder) {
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
pub(crate) fn settle_note(db: &Connection, folder: &Path, noted: Vec<(Uuid, u32)>) {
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
    // In one transaction, because otherwise SQLite locks the file again for every row it looks up.
    let reading = new.unchecked_transaction()?;
    check_rebuilt(&reading)?;
    drop(reading);
    new.close().map_err(|(_, error)| error)?;
    std::fs::OpenOptions::new().write(true).open(&copy.0)?.sync_all()?;

    // From here on the old file has a second name, and that name is never taken away again. If the
    // swap fails, both names lead to the same file, so the extra one takes no room.
    keep(&file)?;
    flush_folder(folder)?;
    let mut lock = Some(old);
    if cfg!(windows) {
        // Windows only replaces a file that nobody has open. Nibla only runs its tests there.
        lock = None;
    }
    // This swaps the files in one step, so there is a whole library at every moment.
    std::fs::rename(&copy.0, &file)?;
    drop(lock);
    flush_folder(folder)
}

/// Gives the damaged library a second name, which it keeps when the new one takes the first.
fn keep(file: &Path) -> Result<()> {
    let mut number = 1;
    loop {
        let kept = file.with_file_name(format!("library.damaged-{number}.sqlite"));
        match std::fs::hard_link(file, &kept) {
            Ok(()) => return Ok(()),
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

/// False if the device surely has too little room for a second library. The copy is about as large
/// as the library, and something must be left for the app to go on with.
fn has_room(folder: &Path) -> bool {
    let mut needed = SPARE_ROOM;
    for name in [LIBRARY, "library.sqlite-wal"] {
        needed += std::fs::metadata(folder.join(name)).map_or(0, |file| file.len());
    }
    // If the device doesn't say, the copy finds out.
    free_room(folder).is_none_or(|free| free >= needed)
}

/// How many bytes the device still has for this app, if it says so.
fn free_room(folder: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(room) = ROOM.get() {
        return Some(room);
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDiskFreeSpaceExW(folder: *const u16, free: *mut u64, size: *mut u64, all_free: *mut u64) -> i32;
        }
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, mut size, mut all_free) = (0, 0, 0);
        // SAFETY: the path ends with a zero, and the three numbers live until the call is over.
        let worked = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut size, &mut all_free) };
        if worked != 0 {
            return Some(free);
        }
    }
    #[cfg(all(unix, target_pointer_width = "64", target_endian = "little"))]
    {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn statvfs(path: *const std::ffi::c_char, answer: *mut u64) -> std::ffi::c_int;
        }
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // The answer takes up to 112 bytes on these systems. This is 512.
        let mut answer = [0_u64; 64];
        // SAFETY: the path ends with a zero, and the system writes less than the answer has room for.
        let worked = unsafe { statvfs(path.as_ptr(), answer.as_mut_ptr()) };
        // The second number is the size of a block. Then come all blocks, the free ones, and the
        // free ones for apps, which Apple's systems store in half as many bytes.
        if worked == 0 && cfg!(target_vendor = "apple") {
            return Some(answer[1].saturating_mul(answer[3] & 0xffff_ffff));
        }
        if worked == 0 && cfg!(any(target_os = "linux", target_os = "android")) {
            return Some(answer[1].saturating_mul(answer[4]));
        }
    }
    None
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
    /// It was read to the end, and has the right line for every row and no other lines.
    is_whole: bool,
    /// The numbers of the rows that it has the right line for, sorted.
    right: Vec<i64>,
    odd: Vec<OddLine>,
    /// How many of its lines lead to no row.
    missing: usize,
    /// If damage stopped the reading: the last rows with a right line before and after that spot.
    gap: Option<(Option<i64>, Option<i64>)>,
}

impl Witness {
    /// True if it says the same as this row.
    fn confirms(&self, row: i64) -> bool {
        self.right.binary_search(&row).is_ok()
    }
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
/// only be trusted if the damage is in the indexes. The top of this file has the three rules.
fn check_rows(new: &Connection, table: &str, indexes: &[Index]) -> Result<()> {
    let mut rows = vec![];
    let mut find = new.prepare(&format!("SELECT rowid FROM main.{table} NOT INDEXED ORDER BY rowid"))?;
    for row in find.query_map([], |row| row.get(0))? {
        rows.push(row?);
    }
    let mut witnesses = vec![];
    for index in indexes {
        witnesses.push(hear(new, table, index, rows.len())?);
    }
    if !witnesses.iter().any(|witness| witness.is_whole) {
        return Err(Error::Damaged(format!("no index can tell if the rows of {table} are all there")));
    }
    for (which, witness) in witnesses.iter().enumerate() {
        if witness.is_whole {
            continue;
        }
        let mut answered: HashSet<i64> = HashSet::new();
        for line in &witness.odd {
            if !is_row_right(new, table, indexes, &witnesses, which, line)? {
                return Err(Error::Damaged(format!("row {} of {table} may be wrong", line.row)));
            }
            answered.insert(line.row);
        }
        for row in &rows {
            if !witness.confirms(*row)
                && !answered.contains(row)
                && !may_be_right(new, table, indexes, &witnesses, which, *row)?
            {
                return Err(Error::Damaged(format!("nothing confirms row {row} of {table}")));
            }
        }
    }
    Ok(())
}

/// Reads an old index from its start. If damage stops that, the rest is read from its end, so that
/// only what is in between says nothing.
fn hear(new: &Connection, table: &str, index: &Index, rows: usize) -> Result<Witness> {
    let mut witness = Witness { is_whole: false, right: vec![], odd: vec![], missing: 0, gap: None };
    let (is_read, before) = hear_from(new, table, index, "ASC", &mut witness)?;
    if !is_read {
        let (_, after) = hear_from(new, table, index, "DESC", &mut witness)?;
        witness.gap = Some((before, after));
    }
    // Damage can lead to the same lines twice. Those must not stand in for lines that are gone.
    witness.right.sort_unstable();
    witness.right.dedup();
    witness.is_whole = is_read && witness.right.len() == rows && witness.odd.is_empty() && witness.missing == 0;
    Ok(witness)
}

/// Reads an old index in one direction. Gives back whether it came to the end, and the last row
/// whose line says the same as the row.
fn hear_from(
    new: &Connection,
    table: &str,
    index: &Index,
    direction: &str,
    witness: &mut Witness,
) -> Result<(bool, Option<i64>)> {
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
    let (mut last_right, mut last) = (None, None);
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
            Some(None) => return Ok((true, last_right)),
            None => return Ok((false, last_right)),
        };
        let row: i64 = line.get(0)?;
        if !line.get::<_, bool>(1)? {
            witness.missing += 1;
        } else if line.get::<_, bool>(2)? {
            witness.right.push(row);
            last_right = Some(row);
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
        if witness.odd.len() + witness.missing > MOST_ODD_LINES {
            return Err(Error::Damaged(format!("{name} has too many wrong lines")));
        }
        last = Some(row);
    }
}

/// Decides between a row and a line of an index that say different things.
fn is_row_right(
    new: &Connection,
    table: &str,
    indexes: &[Index],
    witnesses: &[Witness],
    which: usize,
    line: &OddLine,
) -> Result<bool> {
    let index = &indexes[which];
    // If the index also has the right line for this row, then this one only has a wrong number.
    if witnesses[which].confirms(line.row) {
        return Ok(true);
    }
    let Some(key) = key_of(new, table, index, line.row)? else { return Ok(false) };
    let neighbors = (line.before, line.after);
    for (i, column) in index.columns.iter().enumerate() {
        if key[i] == line.key[i] {
            continue;
        }
        let is_right = match (table, *column) {
            // Another index has these too.
            (_, "page" | "list" | "notebook") => is_confirmed(indexes, witnesses, column, line.row),
            ("entry" | "page", "id") => names_itself(new, table, line.row)?,
            // Nothing else has the place, the date or the id of a shelf. But the line is still where
            // it was when it was right, so the row has to fit there. If both fit, the row is taken,
            // because neither hides anything.
            (_, "place" | "changed" | "id") => fits(new, table, index, neighbors, line.row, &key)?,
            // A wrong value here hides something. The row is only right if the line can't be.
            (_, "parent") => {
                let sql = "SELECT EXISTS (SELECT 1 FROM main.shelf WHERE num IS ?1 AND kind = 0)";
                let is_folder = line.key[i] == Value::Null || new.query_row(sql, [&line.key[i]], |row| row.get(0))?;
                fits(new, table, index, neighbors, line.row, &key)?
                    && !(is_folder && fits(new, table, index, neighbors, line.row, &line.key)?)
            }
            (_, "deleted") => {
                let is_deleted = |value: &Value| *value != Value::Null;
                let may_matter = is_deleted(&key[i]) != is_deleted(&line.key[i]);
                fits(new, table, index, neighbors, line.row, &key)?
                    && !(may_matter && fits(new, table, index, neighbors, line.row, &line.key)?)
            }
            _ => false,
        };
        if !is_right {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Decides if a row can be trusted that this index says nothing about. Its number is known to be
/// right, because another index is whole. Its values are only accepted if something else has them
/// too, or if they are possible and hide nothing.
fn may_be_right(
    new: &Connection,
    table: &str,
    indexes: &[Index],
    witnesses: &[Witness],
    which: usize,
    row: i64,
) -> Result<bool> {
    let index = &indexes[which];
    let Some(key) = key_of(new, table, index, row)? else { return Ok(false) };
    // If damage stopped the reading at one spot, every row without a line belongs there.
    if let Some(gap) = witnesses[which].gap
        && !fits(new, table, index, gap, row, &key)?
    {
        return Ok(false);
    }
    for (column, value) in index.columns.iter().zip(&key) {
        let is_possible = match (table, *column) {
            (_, "page" | "list" | "notebook") => is_confirmed(indexes, witnesses, column, row),
            // Opening the page compares this id with the entry itself, so a wrong one still shows.
            ("entry", "id") => true,
            ("page", "id") => names_itself(new, table, row)?,
            // One wrong bit turns "not deleted" into 0, and would hide the page.
            (_, "deleted") => match value {
                Value::Null => true,
                Value::Integer(date) => *date > 0,
                _ => false,
            },
            (_, "parent") => is_in_sight(new, value)?,
            _ => true,
        };
        if !is_possible {
            return Ok(false);
        }
    }
    Ok(true)
}

/// True if any other index has the same value in this column for this row.
fn is_confirmed(indexes: &[Index], witnesses: &[Witness], column: &str, row: i64) -> bool {
    for (index, witness) in indexes.iter().zip(witnesses) {
        // An index never confirms a row that it was asked about here, so it can't count itself.
        if index.columns.contains(&column) && witness.confirms(row) {
            return true;
        }
    }
    false
}

/// An entry and a page have their id in their own text too. True if that is the one in the row.
fn names_itself(new: &Connection, table: &str, row: i64) -> Result<bool> {
    if table == "entry" {
        return Ok(new.query_row("SELECT id, body FROM main.entry WHERE rowid = ?1", [row], |row| {
            Ok(read_entry(row.get_ref(0)?.as_blob().ok(), bytes_of(row.get_ref(1)?)).is_ok())
        })?);
    }
    Ok(new.query_row("SELECT id, head FROM main.page WHERE num = ?1", [row], |row| {
        let id = row.get_ref(0)?.as_blob().ok().and_then(|id| Uuid::from_slice(id).ok());
        let text = std::str::from_utf8(bytes_of(row.get_ref(1)?)).ok();
        let known = text.and_then(|text| page::fields(text).ok()).and_then(|mut fields| fields.remove("id"));
        Ok(id.is_some_and(|id| known == Some(format!("\"{id}\""))))
    })?)
}

/// True if someone looking through the folders from the home page gets to this one.
fn is_in_sight(new: &Connection, folder: &Value) -> Result<bool> {
    let mut find =
        new.prepare_cached("SELECT parent FROM main.shelf WHERE num = ?1 AND kind = 0 AND deleted IS NULL")?;
    let mut seen = HashSet::new();
    let mut next = folder.clone();
    while next != Value::Null {
        let Value::Integer(num) = next else { return Ok(false) };
        // A folder inside itself never gets to the home page.
        if !seen.insert(num) {
            return Ok(false);
        }
        next = match find.query_row([num], |row| row.get(0)).optional()? {
            Some(parent) => parent,
            None => return Ok(false),
        };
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

/// True if these values belong between the rows of two lines of an index, if it has them.
fn fits(
    new: &Connection,
    table: &str,
    index: &Index,
    (before, after): (Option<i64>, Option<i64>),
    row: i64,
    key: &[Value],
) -> Result<bool> {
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
    let this = (key, row);
    if let Some(row) = before {
        match key_of(new, table, index, row)? {
            Some(before) if is_in_order((&before, row), this) => {}
            _ => return Ok(false),
        }
    }
    if let Some(row) = after {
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
    /// How much room the device says it has.
    static ROOM: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::{Change, Entry, Library, List, Page, Place};

    const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

    /// A rebuild copies and compares only the columns and indexes it knows. If a later version of
    /// the library adds one, this fails until it's in the lists at the top of this file.
    #[test]
    fn the_lists_of_tables_and_indexes_match_the_library() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path()).unwrap();
        let texts = |sql: &str, name: &str| {
            let mut find = store.db.prepare(sql).unwrap();
            let named = find.parameter_count();
            let read = |row: &rusqlite::Row| row.get::<_, String>(0);
            let rows = if named == 0 { find.query_map([], read) } else { find.query_map([name], read) };
            rows.unwrap().map(|row| row.unwrap()).collect::<Vec<_>>()
        };

        let mut tables: Vec<&str> = TABLES.iter().map(|(table, _)| *table).collect();
        tables.sort_unstable();
        assert_eq!(texts("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name", ""), tables);
        let others = texts("SELECT name FROM sqlite_schema WHERE type NOT IN ('table', 'index')", "");
        assert!(others.is_empty(), "a rebuild knows nothing about {others:?}");
        for (table, columns) in TABLES {
            let mut stored = texts("SELECT name FROM pragma_table_xinfo(?1) ORDER BY cid", table);
            // The number of a row only has a column of its own if the table names it.
            if texts("SELECT name FROM pragma_table_xinfo(?1) WHERE pk > 0", table).is_empty() {
                stored.insert(0, "rowid".into());
            }
            assert_eq!(columns.split(", ").collect::<Vec<_>>(), stored, "{table}");
        }

        assert_eq!(INDEXES.map(|(table, _)| table), TABLES.map(|(table, _)| table));
        for (table, indexes) in INDEXES {
            let mut names: Vec<&str> = indexes.iter().map(|index| index.name).collect();
            names.sort_unstable();
            assert_eq!(texts("SELECT name FROM pragma_index_list(?1) ORDER BY name", table), names, "{table}");
            let partial = texts("SELECT name FROM pragma_index_list(?1) WHERE partial", table);
            assert!(partial.is_empty(), "{partial:?} leaves rows out, so it could never be whole");
            for Index { name, columns } in indexes {
                let sql = "SELECT name FROM pragma_index_xinfo(?1) WHERE key ORDER BY seqno";
                assert_eq!(texts(sql, name), *columns, "{name}");
                let sql = "SELECT name FROM pragma_index_xinfo(?1) WHERE key AND (\"desc\" OR coll <> 'BINARY')";
                assert!(texts(sql, name).is_empty(), "{name} has another order than `order_of`");
            }
        }
    }

    /// The system's own answer, read by hand from its memory, must be the one that `df` gives.
    #[test]
    fn the_device_says_how_much_room_it_has() {
        let folder = tempfile::tempdir().unwrap();
        let free = free_room(folder.path());
        if cfg!(any(windows, target_vendor = "apple", target_os = "linux")) {
            let free = free.unwrap();
            assert!(free > 1 << 20 && free < 1 << 50, "{free} bytes");
        }
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            let answer = std::process::Command::new("df").arg("-Pk").arg(folder.path()).output().unwrap();
            let answer = String::from_utf8(answer.stdout).unwrap();
            let kilobytes: u64 = answer.lines().nth(1).unwrap().split_whitespace().nth(3).unwrap().parse().unwrap();
            // Other programs write in between.
            assert!(free.unwrap().abs_diff(kilobytes * 1024) < 1 << 30, "{free:?} bytes, and df says {answer}");
        }
        assert_eq!(free_room(&folder.path().join("nowhere")), None);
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

        // More often than a rebuild may be tried, because these don't count. In the first half the
        // device says that it has too little room, and in the second half it's full all the same.
        let size = std::fs::metadata(&file).unwrap().len();
        for round in 0..2 * (TRIES + 2) {
            let is_known = round < TRIES + 2;
            if is_known {
                ROOM.set(Some(size + SPARE_ROOM - 1));
            } else {
                FULL.set(true);
            }
            let library = Library::open(folder.path()).unwrap();
            FULL.set(false);
            ROOM.set(None);
            let shown = library.page(page.id()).unwrap();
            assert!(shown.damage().is_some());
            assert_eq!(shown.list(List::Items).len(), 200);
            drop(library);
            if round > 0 {
                assert_eq!(read_note(folder.path()), [(page.id(), 0)], "it isn't counted");
            }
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
}
