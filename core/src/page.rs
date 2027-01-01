//! A page in memory. Everything on it is kept as the JSON text it came with, so
//! fields this version doesn't know are saved back exactly as they were.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, Visitor};
use serde_json::value::RawValue;
use uuid::Uuid;

use crate::ink::is_color;
use crate::{Error, Result};

/// The page version this code writes. Newer pages can be read, not changed.
///
/// Newer pages are stored whole, not as rows. So when this number goes up, add an
/// upgrade in `store.rs` that splits those pages, or they'll look empty.
pub(crate) const VERSION: u64 = 1;

/// Above 2^53, JavaScript can't hold whole numbers exactly, so the format stops there.
pub(crate) const LARGEST_NUMBER: u64 = 9_007_199_254_740_991;

/// Field names, each with its value as JSON text.
pub(crate) type Fields = BTreeMap<String, String>;

/// The three lists on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {
    /// What is drawn, back to front.
    Items,
    Lines,
    Hints,
}

impl List {
    pub(crate) const ALL: [List; 3] = [List::Items, List::Lines, List::Hints];

    fn name(self) -> &'static str {
        match self {
            List::Items => "items",
            List::Lines => "lines",
            List::Hints => "hints",
        }
    }
}

/// One entry in a list: a stroke, a line of math, a hint, or something newer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    id: Option<Uuid>,
    kind: Option<String>,
    json: String,
}

impl Entry {
    pub fn parse(json: &str) -> Result<Entry> {
        let fields = fields(json)?;
        let kind: Option<String> = fields.get("kind").and_then(|kind| serde_json::from_str(kind).ok());
        // A typed line sits among the items as {"kind":"line","line":id}.
        let id = fields.get(if kind.as_deref() == Some("line") { "line" } else { "id" });
        Ok(Entry { id: id.and_then(|id| parse_id(id)), kind, json: compact(json) })
    }

    /// How a [`Change`] names this entry. `None` only for something from a newer Nibla.
    pub fn id(&self) -> Option<Uuid> {
        self.id
    }

    /// What sort of item it is, such as `stroke`. Lines and hints have none.
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }

    pub fn json(&self) -> &str {
        &self.json
    }

    /// The same entry with one field changed and every other field kept.
    ///
    /// To change a stroke's points, use [`Stroke::update`](crate::Stroke::update).
    pub fn with(&self, field: &str, json: &str) -> Result<Entry> {
        let mut fields = fields(&self.json)?;
        fields.insert(field.to_owned(), checked(json)?);
        Entry::parse(&write(&fields))
    }
}

/// An entry that can't be read, because the disk damaged it. What is left of it stays in the
/// library, because a damaged page is never written to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagedEntry {
    /// `None` if the damage is in the number that says which list it's in.
    pub list: Option<List>,
    /// The id it is stored under. `None` if that can't be read either.
    pub id: Option<Uuid>,
    /// What is wrong with it.
    pub why: String,
}

/// Where a new entry goes in its list. For items, the end is the front of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Start,
    End,
    After(Uuid),
}

/// One edit to a page. Edits sent together are saved together or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Add {
        list: List,
        entry: Entry,
        place: Place,
    },
    /// Swaps in a new version of the entry with the same id, in the same place.
    Replace {
        list: List,
        entry: Entry,
    },
    Remove {
        list: List,
        id: Uuid,
    },
    /// Sets a field of the page itself, such as `paper` or `bookmark`. `None` removes it.
    Set {
        field: String,
        json: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    id: Uuid,
    version: u64,
    /// Every field except the three lists. A newer page keeps its lists here
    /// too, because this version can't know how they work.
    pub(crate) head: Fields,
    pub(crate) lists: [Vec<Entry>; 3],
    /// See [`Page::damage`]. It's set whenever one of the next two is.
    pub(crate) damage: Option<String>,
    pub(crate) damaged: Vec<DamagedEntry>,
    /// If this is set, `head` is only a stand-in.
    pub(crate) damaged_head: Option<String>,
    /// See [`Page::has_unsaved_changes`]. It's never written into the page itself.
    pub(crate) unsaved: bool,
}

impl Page {
    /// An empty page. `size` and `paper` are JSON, as in the shared format, and must
    /// follow its rules. [`Page::parse`] doesn't check them, so that old pages still open.
    pub fn blank(size: &str, paper: &str) -> Result<Page> {
        check_size(size)?;
        check_paper(paper)?;
        check_fit(size, paper)?;
        let (id, now) = (Uuid::new_v4(), now());
        Page::parse(&format!(
            r#"{{"format":"nibla.page","version":1,"id":"{id}","created":{now},"changed":{now},"size":{},"paper":{},"items":[],"lines":[],"hints":[]}}"#,
            checked(size)?,
            checked(paper)?,
        ))
    }

    pub fn parse(json: &str) -> Result<Page> {
        let mut head = fields(json)?;
        if head.get("format").map(String::as_str) != Some("\"nibla.page\"") {
            return Err(Error::Broken("format is not nibla.page".into()));
        }
        let version = number(&head, "version")?;
        let id = head.get("id").and_then(|id| parse_id(id));
        let id = id.ok_or_else(|| Error::Broken("id is not a lowercase UUID".into()))?;
        let mut lists = [vec![], vec![], vec![]];
        if version == 0 {
            return Err(Error::Broken("version 0 doesn't exist".into()));
        }
        if version == VERSION {
            check_required(&head)?;
            for list in List::ALL {
                lists[list as usize] = take_list(&mut head, list)?;
            }
            check_ids(id, &lists)?;
        }
        Ok(Page::from_store(id, version, head, lists))
    }

    pub(crate) fn from_store(id: Uuid, version: u64, head: Fields, lists: [Vec<Entry>; 3]) -> Page {
        Page { id, version, head, lists, damage: None, damaged: vec![], damaged_head: None, unsaved: false }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// True if a newer Nibla made this page, so it can be shown but not changed.
    pub fn is_newer(&self) -> bool {
        self.version > VERSION
    }

    /// True if changes to this page weren't on the disk yet when it was read. So don't keep
    /// a picture of this copy, and read the page again after [`Library::save`] works.
    ///
    /// It can be true for a moment on a healthy device, when ink arrives during the read.
    /// To warn the writer, use [`Library::trouble`].
    ///
    /// [`Library::save`]: crate::Library::save
    /// [`Library::trouble`]: crate::Library::trouble
    pub fn has_unsaved_changes(&self) -> bool {
        self.unsaved
    }

    /// The entries of one list, in order. Empty for a page from a newer Nibla.
    pub fn list(&self, list: List) -> &[Entry] {
        &self.lists[list as usize]
    }

    /// Says what is wrong if any part of the stored page is known to be damaged. Then the page
    /// can only be read: every change to it is handed back with [`Error::Damaged`], and it can't
    /// be copied into a library.
    ///
    /// The damage may be in how the entries are found, and then no entry is missing. So check
    /// this one to know whether the page can be changed.
    pub fn damage(&self) -> Option<&str> {
        self.damage.as_deref()
    }

    /// The entries that can't be read. They're missing from [`Page::list`], so the app
    /// should tell the writer that something is missing.
    pub fn damaged(&self) -> &[DamagedEntry] {
        &self.damaged
    }

    /// Why the fields of the page itself, such as its paper, can't be read, if they can't.
    /// Then the page shows as an endless white one, with every entry that can be read.
    pub fn damaged_head(&self) -> Option<&str> {
        self.damaged_head.as_deref()
    }

    /// A field of the page itself, as JSON.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.head.get(name).map(String::as_str)
    }

    /// The whole page in the shared format. What can't be read isn't in it, so check
    /// [`Page::damage`] before using it as a backup.
    pub fn to_json(&self) -> String {
        if self.is_newer() {
            return write(&self.head);
        }
        let mut all = self.head.clone();
        for list in List::ALL {
            let entries: Vec<&str> = self.list(list).iter().map(Entry::json).collect();
            all.insert(list.name().into(), format!("[{}]", entries.join(",")));
        }
        write(&all)
    }
}

/// Fields that an edit may not touch: they identify the page, or the library keeps them.
pub(crate) fn is_fixed(field: &str) -> bool {
    ["format", "version", "id", "created", "changed", "items", "lines", "hints"].contains(&field)
}

/// The fields that every page of this version has, apart from its lists.
fn check_required(head: &Fields) -> Result<()> {
    for field in ["created", "changed"] {
        number(head, field)?;
    }
    for field in ["size", "paper"] {
        if !head.contains_key(field) {
            return Err(Error::Broken(format!("{field} is missing")));
        }
    }
    Ok(())
}

/// Reads the head of a stored page of this version. Everything the library stores passes
/// these checks, so if one fails, the disk damaged the head.
pub(crate) fn stored_head(json: &str, id: Uuid, version: u64) -> Result<Fields> {
    let damaged = |why: String| Error::Damaged(format!("the page's own fields: {why}"));
    let head = fields(json).map_err(|error| damaged(error.to_string()))?;
    if head.get("format").map(String::as_str) != Some("\"nibla.page\"") {
        return Err(damaged("the format is wrong".into()));
    }
    if number(&head, "version") != Ok(version) {
        return Err(damaged("the version is wrong".into()));
    }
    if head.get("id").and_then(|id| parse_id(id)) != Some(id) {
        return Err(damaged("the id is wrong".into()));
    }
    check_required(&head).map_err(|error| damaged(error.to_string()))?;
    Ok(head)
}

/// Reads a stored page from a newer Nibla.
pub(crate) fn stored_newer_page(json: &str, id: Uuid, version: u64) -> Result<Page> {
    match Page::parse(json) {
        Ok(page) if page.id == id && page.version == version => Ok(page),
        Ok(_) => Err(Error::Damaged("the page's own fields: the id or version is wrong".into())),
        Err(error) => Err(Error::Damaged(format!("the page's own fields: {error}"))),
    }
}

/// What a page shows when its own fields are damaged: endless white paper, because ink
/// anywhere fits on that.
pub(crate) fn stand_in_head(id: Uuid, changed: u64) -> Result<Fields> {
    let paper = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;
    fields(&format!(
        r#"{{"format":"nibla.page","version":{VERSION},"id":"{id}","created":{changed},"changed":{changed},"size":null,"paper":{paper}}}"#
    ))
}

fn take_list(head: &mut Fields, list: List) -> Result<Vec<Entry>> {
    let name = list.name();
    let json = head.remove(name).ok_or_else(|| Error::Broken(format!("{name} is missing")))?;
    let entries: Vec<&RawValue> = serde_json::from_str(&json)?;
    let entries = entries.iter().map(|entry| Entry::parse(entry.get())).collect::<Result<Vec<_>>>()?;
    let mut seen = HashSet::new();
    for id in entries.iter().filter_map(Entry::id) {
        if !seen.insert(id) {
            return Err(Error::Broken(format!("{name} holds {id} twice")));
        }
    }
    Ok(entries)
}

/// Refuses a page where two lists hold the same id, or an entry has the page's own id.
/// The library rejects every change to such an entry, so its ink could never be edited.
fn check_ids(page: Uuid, lists: &[Vec<Entry>; 3]) -> Result<()> {
    let mut seen: HashMap<Uuid, Vec<(List, &Entry)>> = HashMap::new();
    for list in List::ALL {
        for entry in &lists[list as usize] {
            let Some(id) = entry.id() else { continue };
            if id == page {
                return Err(Error::Broken(format!("{} holds {id}, the page's own id", list.name())));
            }
            let others = seen.entry(id).or_default();
            for (other_list, other) in others.iter() {
                if !may_share_id((*other_list, other), (list, entry)) {
                    return Err(Error::Broken(format!("{} and {} both hold {id}", other_list.name(), list.name())));
                }
            }
            others.push((list, entry));
        }
    }
    Ok(())
}

/// Nothing on a page shares an id, except a typed line and the item that draws it.
pub(crate) fn may_share_id(one: (List, &Entry), other: (List, &Entry)) -> bool {
    match (one, other) {
        ((List::Items, item), (List::Lines, _)) => item.kind() == Some("line"),
        ((List::Lines, _), (List::Items, item)) => item.kind() == Some("line"),
        _ => false,
    }
}

pub(crate) fn number(head: &Fields, field: &str) -> Result<u64> {
    let number = head.get(field).and_then(|json| whole(json)).and_then(|number| u64::try_from(number).ok());
    number.filter(|n| *n <= LARGEST_NUMBER).ok_or_else(|| Error::Broken(format!("{field} is not a whole number")))
}

/// Reads a whole number from JSON, or gives `None`. JSON has one kind of number, so
/// `140`, `140.0` and `1.4e2` are all the same whole number.
///
/// It works on the digits and never rounds. So 140.00000000000000000001 is not whole,
/// though JavaScript would read it as 140. More than 38 digits is `None` too.
pub(crate) fn whole(json: &str) -> Option<i128> {
    let (negative, text) = match json.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, json),
    };
    let (text, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (before, after) = text.split_once('.').unwrap_or((text, ""));
    let digits = format!("{before}{after}");
    if digits.is_empty() || !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let significant = digits.trim_end_matches('0');
    if significant.is_empty() {
        return Some(0); // Whatever the exponent is.
    }
    // How many zeros belong after the last digit that isn't 0. Below 0, there is a fraction.
    let exponent: i32 = exponent.parse().ok()?;
    let dropped = i64::try_from(digits.len() - significant.len()).ok()?;
    let zeros = i64::from(exponent) + dropped - i64::try_from(after.len()).ok()?;
    let zeros = u32::try_from(zeros).ok()?;
    let size = significant.trim_start_matches('0').parse::<i128>().ok()?.checked_mul(10_i128.checked_pow(zeros)?)?;
    if negative {
        return Some(-size);
    }
    Some(size)
}

/// A length that is more than 0, as the size of a page or the space between lines.
fn length(fields: &Fields, name: &str) -> Result<i128> {
    let length = fields.get(name).and_then(|json| whole(json));
    match length {
        Some(length) if (1..=1_000_000_000).contains(&length) => Ok(length),
        _ => Err(Error::Broken(format!("{name} is not a whole number from 1 to 1000000000"))),
    }
}

fn check_color(fields: &Fields, name: &str) -> Result<()> {
    let color: Option<String> = fields.get(name).and_then(|json| serde_json::from_str(json).ok());
    match color {
        Some(color) if is_color(&color) => Ok(()),
        _ => Err(Error::Broken(format!("{name} is not #rrggbbaa"))),
    }
}

/// Checks a size by the rules of the shared format. Fields it doesn't know are fine.
pub(crate) fn check_size(json: &str) -> Result<()> {
    if json.trim() == "null" {
        return Ok(());
    }
    let size = fields(json)?;
    length(&size, "width")?;
    length(&size, "height")?;
    Ok(())
}

/// Checks a paper by the rules of the shared format. A kind it doesn't know comes from a
/// newer Nibla, so that is kept as it is. So are fields it doesn't know.
pub(crate) fn check_paper(json: &str) -> Result<()> {
    let paper = fields(json)?;
    let text = |name: &str| -> Option<String> { serde_json::from_str(paper.get(name)?).ok() };
    let kind = text("kind").ok_or_else(|| Error::Broken("paper needs a kind".into()))?;
    if kind == "file" {
        let is_hex = |c: char| matches!(c, '0'..='9' | 'a'..='f');
        let file = text("file").unwrap_or_default();
        if file.len() != 64 || !file.chars().all(is_hex) {
            return Err(Error::Broken("the paper's file is not a fingerprint".into()));
        }
        let page = paper.get("page").and_then(|json| whole(json)).unwrap_or(0);
        if page < 1 {
            return Err(Error::Broken("the paper's page is not a whole number from 1".into()));
        }
    }
    if kind == "plain" {
        check_color(&paper, "color")?;
        let pattern = text("pattern").unwrap_or_default();
        if pattern == "blank" {
            if paper.contains_key("patternColor") || paper.contains_key("spacing") {
                return Err(Error::Broken("blank paper has no patternColor or spacing".into()));
            }
        } else if ["lined", "grid", "dotted"].contains(&pattern.as_str()) {
            check_color(&paper, "patternColor")?;
            length(&paper, "spacing")?;
        } else {
            return Err(Error::Broken("the paper's pattern is not blank, lined, grid or dotted".into()));
        }
        if let Some(margin) = paper.get("margin") {
            let margin = fields(margin)?;
            length(&margin, "x")?;
            check_color(&margin, "color")?;
        }
    }
    Ok(())
}

/// Checks that a size and a paper can go together. If one of them is broken, that was
/// stored by an older Nibla, and there is nothing to compare the other one with.
pub(crate) fn check_fit(size: &str, paper: &str) -> Result<()> {
    if check_size(size).is_err() || check_paper(paper).is_err() {
        return Ok(());
    }
    let paper = fields(paper)?;
    // Decoded, because JSON may write "file" as "\u0066ile" too.
    let kind: Option<String> = paper.get("kind").and_then(|json| serde_json::from_str(json).ok());
    let is_endless = size.trim() == "null";
    if kind.as_deref() == Some("file") && is_endless {
        return Err(Error::Broken("an endless page can't have a file as its paper".into()));
    }
    if kind.as_deref() == Some("plain")
        && let Some(margin) = paper.get("margin")
    {
        if is_endless {
            return Err(Error::Broken("an endless page can't have a margin line".into()));
        }
        if length(&fields(margin)?, "x")? >= length(&fields(size)?, "width")? {
            return Err(Error::Broken("the margin line must be inside the page".into()));
        }
    }
    Ok(())
}

/// Only the exact form the shared format allows, so that one id has one spelling.
fn parse_id(json: &str) -> Option<Uuid> {
    let text: String = serde_json::from_str(json).ok()?;
    Uuid::parse_str(&text).ok().filter(|id| id.to_string() == text)
}

/// Splits a JSON object into its fields. A repeated field is an error, because
/// keeping only one copy could silently lose ink.
pub(crate) fn fields(json: &str) -> Result<Fields> {
    struct Unique(Fields);
    impl<'de> Deserialize<'de> for Unique {
        fn deserialize<D: Deserializer<'de>>(json: D) -> std::result::Result<Self, D::Error> {
            json.deserialize_map(Collect).map(Unique)
        }
    }
    struct Collect;
    impl<'de> Visitor<'de> for Collect {
        type Value = Fields;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a JSON object")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Fields, A::Error> {
            let mut fields = Fields::new();
            while let Some((name, value)) = map.next_entry::<String, &RawValue>()? {
                if fields.contains_key(&name) {
                    return Err(A::Error::custom(format!("{name} appears twice")));
                }
                fields.insert(name, compact(value.get()));
            }
            Ok(fields)
        }
    }
    Ok(serde_json::from_str::<Unique>(json)?.0)
}

pub(crate) fn write(fields: &Fields) -> String {
    let pairs: Vec<String> =
        fields.iter().map(|(name, json)| format!("{}:{json}", serde_json::Value::from(name.as_str()))).collect();
    format!("{{{}}}", pairs.join(","))
}

/// JSON text that has been checked and stripped of spaces.
pub(crate) fn checked(json: &str) -> Result<String> {
    let raw: &RawValue = serde_json::from_str(json)?;
    Ok(compact(raw.get()))
}

/// Drops the spaces between JSON tokens. Numbers and text stay as written.
fn compact(json: &str) -> String {
    let (mut in_text, mut escaped) = (false, false);
    json.chars()
        .filter(|&c| {
            if in_text {
                in_text = escaped || c != '"';
                escaped = !escaped && c == '\\';
                return true;
            }
            in_text = c == '"';
            !c.is_ascii_whitespace()
        })
        .collect()
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}
