//! Lets Swift call the core and the handwriting reader. This only translates: every rule
//! about notes lives in `nibla-core`, and names match it unless Swift already uses the name.
//!
//! Both are in this one library on purpose. Each Rust library for the app brings its own copy
//! of Rust's standard library, and two copies in one app can clash.
//!
//! UniFFI reads this file and writes the matching Swift, so the two sides can't
//! drift apart. See `docs/adr/0010-swift-calls-the-core-through-uniffi.md`.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use nibla_core::{self as core, Channel, Fingerprint, Kind, Listing, PageListing, Place, Uuid};
use nibla_reader::ffi::Model;

// With this setting a bug in the reader would end the app at once, with ink still unsaved.
#[cfg(panic = "abort")]
compile_error!("build the app's library with panic = \"unwind\", so that a bug in the reader can be caught");

uniffi::setup_scaffolding!();

uniffi::custom_type!(Uuid, String, {
    remote,
    lower: |id| id.to_string(),
    try_lift: |text| Ok(Uuid::parse_str(&text)?),
});

uniffi::custom_type!(Fingerprint, String, {
    remote,
    lower: |fingerprint| fingerprint.to_string(),
    try_lift: |text| Ok(text.parse::<Fingerprint>()?),
});

/// One channel of a stroke, which is `[Int64]` in Swift. It crosses as plain bytes, because
/// UniFFI hands over a list number by number, and a full page has hundreds of thousands.
pub struct Values(Vec<i64>);

uniffi::custom_type!(Values, Vec<u8>, {
    lower: |values| values.0.iter().flat_map(|value| value.to_le_bytes()).collect(),
    try_lift: |bytes| {
        let (values, rest) = bytes.as_chunks();
        uniffi::deps::anyhow::ensure!(rest.is_empty(), "a channel ends halfway through a number");
        Ok(Values(values.iter().map(|value| i64::from_le_bytes(*value)).collect()))
    },
});

/// Called `Error` in the core, which Swift already uses.
pub type NiblaError = core::Error;
/// Called `List` in the core, which SwiftUI already uses.
pub type PageList = core::List;

type Result<T> = std::result::Result<T, NiblaError>;

// The definitions marked `remote` repeat the core's own. The build fails if they differ.

#[uniffi::remote(Error)]
pub enum NiblaError {
    Broken(String),
    NoSuchPage(Uuid),
    NotInLibrary(Uuid),
    WrongKind(Uuid),
    IntoItself(Uuid),
    Deleted(Uuid),
    PageExists(Uuid),
    NoSuchEntry(Uuid),
    EntryExists(Uuid),
    NoSuchFile(Fingerprint),
    UnsupportedFile,
    NewerPage,
    NewerLibrary,
    NotALibrary,
    Damaged(String),
    Full,
    Busy,
    Storage(String),
}

/// The error in plain words.
#[uniffi::export]
pub fn describe(error: NiblaError) -> String {
    error.to_string()
}

#[uniffi::remote(Enum)]
pub enum PageList {
    Items,
    Lines,
    Hints,
}

#[uniffi::remote(Enum)]
pub enum Place {
    Start,
    End,
    After(Uuid),
}

#[uniffi::remote(Enum)]
pub enum Kind {
    Folder,
    Notebook,
}

/// What the home page shows for one folder or notebook. Times are milliseconds since 1970.
#[uniffi::remote(Record)]
pub struct Listing {
    pub id: Uuid,
    pub kind: Kind,
    pub name: String,
    pub color: Option<String>,
    pub parent: Option<Uuid>,
    pub created: u64,
    pub changed: u64,
    pub deleted: Option<u64>,
    pub pages: u64,
}

#[uniffi::remote(Record)]
pub struct PageListing {
    pub id: Uuid,
    pub changed: u64,
}

/// What the pen measured, one value for each point. `formats/README.md` gives the units.
#[derive(uniffi::Record)]
pub struct Points {
    pub x: Values,
    pub y: Values,
    pub t: Values,
    #[uniffi(default)]
    pub force: Option<Values>,
    #[uniffi(default)]
    pub altitude: Option<Values>,
    #[uniffi(default)]
    pub azimuth: Option<Values>,
    #[uniffi(default)]
    pub roll: Option<Values>,
    #[uniffi(default)]
    pub width: Option<Values>,
}

/// One mark of the pen.
#[derive(uniffi::Record)]
pub struct Stroke {
    pub id: Uuid,
    pub tool: String,
    pub color: String,
    pub width: i64,
    pub dash: String,
    pub start: u64,
    pub points: Points,
}

impl From<Stroke> for core::Stroke {
    fn from(stroke: Stroke) -> Self {
        let Stroke { id, tool, color, width, dash, start, points } = stroke;
        let Points { x, y, t, force, altitude, azimuth, roll, width: widths } = points;
        let mut points = BTreeMap::from([(Channel::X, x.0), (Channel::Y, y.0), (Channel::T, t.0)]);
        let optional = [
            (Channel::Force, force),
            (Channel::Altitude, altitude),
            (Channel::Azimuth, azimuth),
            (Channel::Roll, roll),
            (Channel::Width, widths),
        ];
        points.extend(optional.into_iter().filter_map(|(channel, values)| Some((channel, values?.0))));
        core::Stroke { id, tool, color, width, dash, start, points }
    }
}

impl From<core::Stroke> for Stroke {
    fn from(stroke: core::Stroke) -> Self {
        let core::Stroke { id, tool, color, width, dash, start, points: saved } = stroke;
        let mut points = Points {
            x: Values(vec![]),
            y: Values(vec![]),
            t: Values(vec![]),
            force: None,
            altitude: None,
            azimuth: None,
            roll: None,
            width: None,
        };
        // A match, so that a new channel in the core can't be forgotten here.
        for (channel, values) in saved {
            let values = Values(values);
            match channel {
                Channel::X => points.x = values,
                Channel::Y => points.y = values,
                Channel::T => points.t = values,
                Channel::Force => points.force = Some(values),
                Channel::Altitude => points.altitude = Some(values),
                Channel::Azimuth => points.azimuth = Some(values),
                Channel::Roll => points.roll = Some(values),
                Channel::Width => points.width = Some(values),
            }
        }
        Stroke { id, tool, color, width, dash, start, points }
    }
}

/// One entry in a page's list: a stroke, a line of math, a hint, or something newer.
#[derive(uniffi::Object)]
pub struct Entry(core::Entry);

#[uniffi::export]
impl Entry {
    #[uniffi::constructor]
    pub fn parse(json: &str) -> Result<Self> {
        core::Entry::parse(json).map(Entry)
    }

    /// A new stroke, ready to add to a page.
    #[uniffi::constructor]
    pub fn from_stroke(stroke: Stroke) -> Result<Self> {
        core::Stroke::from(stroke).to_entry().map(Entry)
    }

    /// How a change names this entry. Missing only for something from a newer Nibla.
    pub fn id(&self) -> Option<Uuid> {
        self.0.id()
    }

    /// What sort of item it is, such as `stroke`. Lines and hints have none.
    pub fn kind(&self) -> Option<String> {
        self.0.kind().map(Into::into)
    }

    pub fn json(&self) -> String {
        self.0.json().into()
    }

    /// Reads this entry as a stroke.
    pub fn stroke(&self) -> Result<Stroke> {
        core::Stroke::from_entry(&self.0).map(Into::into)
    }

    /// This saved stroke with new values. Keeps what a newer Nibla added to it.
    pub fn with_stroke(&self, stroke: Stroke) -> Result<Self> {
        core::Stroke::from(stroke).update(&self.0).map(Entry)
    }

    /// The same entry with one field changed, given as JSON.
    pub fn with_field(&self, field: &str, json: &str) -> Result<Self> {
        self.0.with(field, json).map(Entry)
    }
}

/// One edit to a page. Edits sent together are saved together or not at all.
#[derive(uniffi::Enum)]
pub enum Change {
    Add {
        list: PageList,
        entry: Arc<Entry>,
        place: Place,
    },
    /// Swaps in a new version of the entry with the same id, in the same place.
    Replace {
        list: PageList,
        entry: Arc<Entry>,
    },
    Remove {
        list: PageList,
        id: Uuid,
    },
    /// Sets a field of the page itself, such as `paper`. No JSON removes it.
    Set {
        field: String,
        json: Option<String>,
    },
}

impl From<Change> for core::Change {
    fn from(change: Change) -> Self {
        match change {
            Change::Add { list, entry, place } => core::Change::Add { list, entry: entry.0.clone(), place },
            Change::Replace { list, entry } => core::Change::Replace { list, entry: entry.0.clone() },
            Change::Remove { list, id } => core::Change::Remove { list, id },
            Change::Set { field, json } => core::Change::Set { field, json },
        }
    }
}

impl From<core::Change> for Change {
    fn from(change: core::Change) -> Self {
        match change {
            core::Change::Add { list, entry, place } => Change::Add { list, entry: Arc::new(Entry(entry)), place },
            core::Change::Replace { list, entry } => Change::Replace { list, entry: Arc::new(Entry(entry)) },
            core::Change::Remove { list, id } => Change::Remove { list, id },
            core::Change::Set { field, json } => Change::Set { field, json },
        }
    }
}

/// Changes that made no sense, handed back so that no ink vanishes silently.
#[derive(uniffi::Record)]
pub struct Rejected {
    pub page: Uuid,
    pub changes: Vec<Change>,
    pub why: NiblaError,
}

/// A page as it was when it was read. Later changes don't appear in it.
#[derive(uniffi::Object)]
pub struct Page(core::Page);

#[uniffi::export]
impl Page {
    /// An empty page. `size` and `paper` are JSON, as in the shared format.
    #[uniffi::constructor]
    pub fn blank(size: &str, paper: &str) -> Result<Self> {
        core::Page::blank(size, paper).map(Page)
    }

    #[uniffi::constructor]
    pub fn parse(json: &str) -> Result<Self> {
        core::Page::parse(json).map(Page)
    }

    pub fn id(&self) -> Uuid {
        self.0.id()
    }

    /// True if a newer Nibla made this page, so it can be shown but not changed.
    pub fn is_newer(&self) -> bool {
        self.0.is_newer()
    }

    /// True if changes to this page weren't on the disk yet when it was read. So don't keep a
    /// picture of this copy, and read the page again after `save` works. It can be true for a
    /// moment on a healthy device, so warn the writer from `trouble`, not from this.
    pub fn has_unsaved_changes(&self) -> bool {
        self.0.has_unsaved_changes()
    }

    /// The entries of one list, in order. Empty for a page from a newer Nibla.
    pub fn list(&self, list: PageList) -> Vec<Arc<Entry>> {
        self.0.list(list).iter().map(|entry| Arc::new(Entry(entry.clone()))).collect()
    }

    /// A field of the page itself, as JSON.
    pub fn field(&self, name: &str) -> Option<String> {
        self.0.field(name).map(Into::into)
    }

    /// The whole page in the shared format.
    pub fn json(&self) -> String {
        self.0.to_json()
    }
}

fn plain(pages: Vec<Arc<Page>>) -> Vec<core::Page> {
    pages.iter().map(|page| page.0.clone()).collect()
}

/// Everything one person has stored in Nibla, kept in one folder.
///
/// `change`, `trouble` and `takeRejected` return at once. Everything else can wait
/// for the disk, so call it off the app's main thread. That includes letting go of the
/// last reference, which closes the library: call `save` first, to learn whether it worked.
#[derive(uniffi::Object)]
pub struct Library(core::Library);

#[uniffi::export]
impl Library {
    /// Opens the library in this folder, or starts an empty one.
    #[uniffi::constructor]
    pub fn open(folder: &str) -> Result<Self> {
        core::Library::open(folder).map(Library)
    }

    /// Reads a page, including any changes still waiting to be saved.
    pub fn page(&self, id: Uuid) -> Result<Page> {
        self.0.page(id).map(Page)
    }

    /// Changes a page. Returns at once, before anything is saved.
    pub fn change(&self, page: Uuid, changes: Vec<Change>) {
        self.0.change(page, changes.into_iter().map(Into::into).collect())
    }

    /// Waits until every change so far is on the disk. After an error, the changes
    /// are kept and tried again.
    pub fn save(&self) -> Result<()> {
        self.0.save()
    }

    /// Why changes aren't being saved right now, if they aren't. Show `describe` of this to the writer.
    pub fn trouble(&self) -> Option<NiblaError> {
        self.0.trouble()
    }

    /// Hands over the changes that couldn't be made since the last call.
    pub fn take_rejected(&self) -> Vec<Rejected> {
        let rejected = self.0.take_rejected().into_iter();
        rejected
            .map(|core::Rejected { page, changes, why }| Rejected {
                page,
                changes: changes.into_iter().map(Into::into).collect(),
                why,
            })
            .collect()
    }

    /// What is in a folder, by name. No folder means the home page.
    pub fn contents(&self, folder: Option<Uuid>) -> Result<Vec<Listing>> {
        self.0.contents(folder)
    }

    /// One folder or notebook, even if it has been deleted.
    pub fn listing(&self, id: Uuid) -> Result<Listing> {
        self.0.listing(id)
    }

    pub fn new_folder(&self, name: &str, color: Option<String>, parent: Option<Uuid>) -> Result<Uuid> {
        self.0.new_folder(name, color.as_deref(), parent)
    }

    pub fn new_notebook(
        &self,
        name: &str,
        color: Option<String>,
        parent: Option<Uuid>,
        pages: Vec<Arc<Page>>,
    ) -> Result<Uuid> {
        self.0.new_notebook(name, color.as_deref(), parent, &plain(pages))
    }

    pub fn rename(&self, id: Uuid, name: &str) -> Result<()> {
        self.0.rename(id, name)
    }

    pub fn recolor(&self, id: Uuid, color: Option<String>) -> Result<()> {
        self.0.recolor(id, color.as_deref())
    }

    /// Moves folders and notebooks into a folder, or to the home page.
    pub fn move_to(&self, ids: Vec<Uuid>, parent: Option<Uuid>) -> Result<()> {
        self.0.move_to(&ids, parent)
    }

    /// Hides folders and notebooks. `restore` brings them back.
    pub fn delete(&self, ids: Vec<Uuid>) -> Result<()> {
        self.0.delete(&ids)
    }

    pub fn restore(&self, ids: Vec<Uuid>) -> Result<()> {
        self.0.restore(&ids)
    }

    /// Deleted folders and notebooks, newest first.
    pub fn deleted(&self) -> Result<Vec<Listing>> {
        self.0.deleted()
    }

    /// The pages of a notebook, in order.
    pub fn pages(&self, notebook: Uuid) -> Result<Vec<PageListing>> {
        self.0.pages(notebook)
    }

    /// Pages deleted from a notebook, in the order they had.
    pub fn deleted_pages(&self, notebook: Uuid) -> Result<Vec<PageListing>> {
        self.0.deleted_pages(notebook)
    }

    /// Adds new or imported pages together, keeping their order.
    pub fn add_pages(&self, notebook: Uuid, place: Place, pages: Vec<Arc<Page>>) -> Result<()> {
        self.0.add_pages(notebook, place, &plain(pages))
    }

    pub fn move_pages(&self, pages: Vec<Uuid>, notebook: Uuid, place: Place) -> Result<()> {
        self.0.move_pages(&pages, notebook, place)
    }

    pub fn delete_pages(&self, pages: Vec<Uuid>) -> Result<()> {
        self.0.delete_pages(&pages)
    }

    pub fn restore_pages(&self, pages: Vec<Uuid>) -> Result<()> {
        self.0.restore_pages(&pages)
    }
}

/// Why a line couldn't be read. The ink is never touched.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum ReaderError {
    /// There is no weights file at this place.
    MissingWeights,
    /// The weights file is there, but the device couldn't read it. Says why.
    UnreadableWeights(String),
    /// The weights file isn't whole, or isn't one this reader can use. Says why.
    DamagedWeights(String),
    /// One of the entries isn't a stroke, or is a broken one. Says why.
    NotAStroke(String),
    /// The reader has a bug that this ink or this file set off. It can still be used.
    Crashed,
}

impl std::fmt::Display for ReaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ReaderError::MissingWeights => write!(f, "the handwriting reader's file is missing"),
            ReaderError::UnreadableWeights(why) => write!(f, "the handwriting reader's file can't be opened: {why}"),
            ReaderError::DamagedWeights(why) => write!(f, "the handwriting reader's file is damaged: {why}"),
            ReaderError::NotAStroke(why) => write!(f, "only strokes can be read: {why}"),
            ReaderError::Crashed => write!(f, "the handwriting reader stopped because of a bug"),
        }
    }
}

// UniFFI's errors have to be Rust errors too.
impl std::error::Error for ReaderError {}

/// The reader's error in plain words.
#[uniffi::export]
pub fn describe_reader(error: ReaderError) -> String {
    error.to_string()
}

/// Turns a panic into an error. A panic is how Rust stops when it finds a bug.
fn caught<T>(work: impl FnOnce() -> T) -> std::result::Result<T, ReaderError> {
    // Safe to go on afterwards: a reader never changes once it is loaded.
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| ReaderError::Crashed)
}

/// What the reader believes a line says.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Reading {
    pub latex: String,
    /// The whole `reading` of a line, as in the shared format. It links symbols to strokes.
    pub json: String,
    /// Strokes the reader left out. If there are any, don't check math with this reading.
    pub unread: Vec<Uuid>,
}

/// Reads handwriting. Several threads may use one at the same time.
///
/// Opening it and reading can each take a second or more, so call both off the app's main thread.
#[derive(uniffi::Object)]
pub struct LineReader(Box<dyn nibla_reader::Reader>);

#[uniffi::export]
impl LineReader {
    /// Loads the reader's weights from this file.
    #[uniffi::constructor]
    pub fn open(file: &str) -> std::result::Result<Self, ReaderError> {
        let weights = std::fs::read(file).map_err(|error| match error.kind() {
            ErrorKind::NotFound => ReaderError::MissingWeights,
            _ => ReaderError::UnreadableWeights(error.to_string()),
        })?;
        let model = caught(|| Model::load(&weights))?.map_err(ReaderError::DamagedWeights)?;
        Ok(LineReader(Box::new(model)))
    }

    /// Reads the strokes of one line. Nothing means it couldn't be read, so it stays as ink.
    pub fn read(&self, strokes: Vec<Arc<Entry>>) -> std::result::Result<Option<Reading>, ReaderError> {
        let mut line = Vec::with_capacity(strokes.len());
        for entry in &strokes {
            let stroke =
                core::Stroke::from_entry(&entry.0).map_err(|error| ReaderError::NotAStroke(error.to_string()))?;
            line.push(ink(&stroke));
        }
        caught(|| {
            let reading = self.0.read(&line)?;
            let left_out = reading.unread(&line);
            let mut unread = vec![];
            for (entry, stroke) in strokes.iter().zip(&line) {
                if left_out.contains(&stroke.id.as_str()) {
                    unread.extend(entry.id());
                }
            }
            let json = serde_json::to_string(&reading).expect("a reading is plain text and numbers");
            Some(Reading { latex: reading.latex, json, unread })
        })
    }
}

/// The part of a stroke that the reader looks at.
fn ink(stroke: &core::Stroke) -> nibla_reader::Stroke {
    // The core never gives a stroke without x and y, or with more of one than the other.
    let (x, y) = (&stroke.points[&Channel::X], &stroke.points[&Channel::Y]);
    let mut points = Vec::with_capacity(x.len());
    for (x, y) in x.iter().zip(y) {
        points.push((*x as f64, *y as f64));
    }
    nibla_reader::Stroke { id: stroke.id.to_string(), points }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nibla_reader::{MadeBy, Stroke as Ink};

    /// A reader with a bug that shows only when a line has two strokes.
    struct Buggy;

    impl nibla_reader::Reader for Buggy {
        fn made_by(&self) -> MadeBy {
            MadeBy { name: "buggy".into(), version: "1".into() }
        }

        fn read(&self, strokes: &[Ink]) -> Option<nibla_reader::Reading> {
            if strokes.len() == 2 {
                panic!("a made-up bug");
            }
            None
        }
    }

    fn entry(points: &[i64]) -> Arc<Entry> {
        let values = || Values(points.to_vec());
        let points = Points {
            x: values(),
            y: values(),
            t: Values((0..points.len() as i64).collect()),
            force: None,
            altitude: None,
            azimuth: None,
            roll: None,
            width: None,
        };
        let stroke = Stroke {
            id: Uuid::new_v4(),
            tool: "pen".into(),
            color: "#000000ff".into(),
            width: 100,
            dash: "solid".into(),
            start: 0,
            points,
        };
        Arc::new(Entry::from_stroke(stroke).unwrap())
    }

    #[test]
    fn a_bug_in_the_reader_is_an_error_and_the_ink_is_still_saved() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().to_str().unwrap();
        let library = Library::open(folder).unwrap();
        let size = r#"{"width":61200,"height":79200}"#;
        let paper = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;
        let page = Arc::new(Page::blank(size, paper).unwrap());
        library.new_notebook("Test", None, None, vec![page.clone()]).unwrap();
        let ink = entry(&[1, 2, 3]);
        library.change(page.id(), vec![Change::Add { list: PageList::Items, entry: ink.clone(), place: Place::End }]);

        let reader = LineReader(Box::new(Buggy));
        assert_eq!(reader.read(vec![ink.clone(), entry(&[4])]), Err(ReaderError::Crashed));
        assert_eq!(reader.read(vec![ink.clone()]), Ok(None)); // It can still be used.

        library.save().unwrap();
        drop(library);
        let saved = Library::open(folder).unwrap().page(page.id()).unwrap().list(PageList::Items);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].id(), ink.id());
    }

    #[test]
    fn says_what_is_wrong_with_the_weights() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("weights");
        let open = || LineReader::open(file.to_str().unwrap()).err().unwrap();
        assert_eq!(open(), ReaderError::MissingWeights);
        let header = r#"{"a":{"dtype":"F32","shape":[1],"data_offsets":[0,4]}}"#;
        let whole = [&(header.len() as u64).to_le_bytes(), header.as_bytes(), &[0; 4]].concat();
        // Empty, cut short, not a weights file, and one without the reader's tables.
        for bytes in [&[][..], &whole[..20], &[0xff; 100], &whole] {
            std::fs::write(&file, bytes).unwrap();
            let error = open();
            assert!(matches!(error, ReaderError::DamagedWeights(_)), "{error:?}");
            assert!(describe_reader(error).starts_with("the handwriting reader's file is damaged: "));
        }
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap(); // It's there, but it can't be read as a file.
        assert!(matches!(open(), ReaderError::UnreadableWeights(_)));
    }

    #[test]
    fn only_strokes_can_be_read() {
        let text = r#"{"id":"00000000-0000-4000-8000-000000000001","kind":"text"}"#;
        let reader = LineReader(Box::new(Buggy));
        let error = reader.read(vec![Arc::new(Entry::parse(text).unwrap())]).unwrap_err();
        assert!(matches!(error, ReaderError::NotAStroke(_)), "{error:?}");
    }
}
