//! A page in memory. Everything on it is kept as the JSON text it came with, so
//! fields this version doesn't know are saved back exactly as they were.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, Visitor};
use serde_json::value::RawValue;
use uuid::Uuid;

use crate::{Error, Result};

/// The page version this code writes. Newer pages can be read, not changed.
///
/// Newer pages are stored whole, not as rows. So when this number goes up, add an
/// upgrade in `store.rs` that splits those pages, or they'll look empty.
pub(crate) const VERSION: u64 = 1;

/// Above 2^53, JavaScript can't hold whole numbers exactly, so the format stops there.
pub(crate) const LARGEST_NUMBER: u64 = 9_007_199_254_740_991;

/// Field names, each with its value as JSON text.
type Fields = BTreeMap<String, String>;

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
    /// See [`Page::has_unsaved_changes`]. It's never written into the page itself.
    pub(crate) unsaved: bool,
}

impl Page {
    /// An empty page. `size` and `paper` are JSON, as in the shared format.
    pub fn blank(size: &str, paper: &str) -> Result<Page> {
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
            for field in ["created", "changed"] {
                number(&head, field)?;
            }
            for field in ["size", "paper"] {
                if !head.contains_key(field) {
                    return Err(Error::Broken(format!("{field} is missing")));
                }
            }
            for list in List::ALL {
                lists[list as usize] = take_list(&mut head, list)?;
            }
            check_ids(id, &lists)?;
        }
        Ok(Page { id, version, head, lists, unsaved: false })
    }

    pub(crate) fn from_store(id: Uuid, version: u64, head: Fields, lists: [Vec<Entry>; 3]) -> Page {
        Page { id, version, head, lists, unsaved: false }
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

    /// True if this copy shows changes that weren't on the disk yet when it was read,
    /// for example because the device is full. It doesn't change by itself: once
    /// [`Library::save`](crate::Library::save) works, read the page again.
    pub fn has_unsaved_changes(&self) -> bool {
        self.unsaved
    }

    /// The entries of one list, in order. Empty for a page from a newer Nibla.
    pub fn list(&self, list: List) -> &[Entry] {
        &self.lists[list as usize]
    }

    /// A field of the page itself, as JSON.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.head.get(name).map(String::as_str)
    }

    /// The whole page in the shared format.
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
    // JSON has one kind of number, so 1.0 is a whole number too.
    let whole = head.get(field).map(|json| match json.split_once('.') {
        Some((whole, zeros)) if zeros.chars().all(|digit| digit == '0') => whole,
        _ => json,
    });
    whole
        .and_then(|text| text.parse().ok())
        .filter(|n| *n <= LARGEST_NUMBER)
        .ok_or_else(|| Error::Broken(format!("{field} is not a whole number")))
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
