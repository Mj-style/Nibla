//! Opening, changing and saving pages through the public interface.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nibla_core::{Change, Channel, Entry, Error, Library, List, Page, Place, Stroke, Uuid};
use serde_json::Value;

const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

fn example(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../formats/examples").join(name);
    std::fs::read_to_string(path).unwrap()
}

fn blank() -> Page {
    Page::blank(r#"{"width":61200,"height":79200}"#, PAPER).unwrap()
}

fn keep(library: &Library, page: &Page) -> Result<Uuid, Error> {
    library.new_notebook("Test", None, None, std::slice::from_ref(page))
}

fn stroke() -> Entry {
    let points = [(Channel::X, vec![9000, 9210, 9200]), (Channel::Y, vec![10, -5, 0]), (Channel::T, vec![0, 4, 8])];
    Stroke {
        id: Uuid::new_v4(),
        tool: "pen".into(),
        color: "#1a1a1aff".into(),
        width: 140,
        dash: "solid".into(),
        start: 1798390832800,
        points: BTreeMap::from(points),
    }
    .to_entry()
    .unwrap()
}

fn add(entry: &Entry, place: Place) -> Change {
    Change::Add { list: List::Items, entry: entry.clone(), place }
}

fn ids(page: &Page) -> Vec<Uuid> {
    page.list(List::Items).iter().map(|entry| entry.id().unwrap()).collect()
}

/// Closes the library and opens it again, so tests see what is on the disk.
fn reopen(library: Library, folder: &tempfile::TempDir) -> Library {
    library.save().unwrap();
    drop(library);
    Library::open(folder.path()).unwrap()
}

#[test]
fn every_example_page_comes_back_with_nothing_lost() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let mut pages = vec![];
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../formats/examples");
    for file in std::fs::read_dir(examples).unwrap() {
        let json = std::fs::read_to_string(file.unwrap().path()).unwrap();
        let before: Value = serde_json::from_str(&json).unwrap();
        if before["format"] == "nibla.page" {
            let page = Page::parse(&json).unwrap();
            keep(&library, &page).unwrap();
            pages.push((page.id(), before));
        }
    }
    assert!(pages.len() >= 6);
    let library = reopen(library, &folder);
    for (id, before) in pages {
        let after: Value = serde_json::from_str(&library.page(id).unwrap().to_json()).unwrap();
        assert_eq!(after, before);
    }
}

#[test]
fn unknown_fields_survive_editing_too() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = Page::parse(&example("from-a-newer-app.json")).unwrap();
    keep(&library, &page).unwrap();
    let old = &page.list(List::Items)[1];
    let red = old.with("color", r##""#ff0000ff""##).unwrap();
    library.change(
        page.id(),
        vec![
            Change::Replace { list: List::Items, entry: red },
            Change::Set { field: "bookmark".into(), json: Some(r#"{"note":"exam"}"#.into()) },
            add(&stroke(), Place::End),
        ],
    );
    let after: Value = serde_json::from_str(&reopen(library, &folder).page(page.id()).unwrap().to_json()).unwrap();
    assert_eq!(after["items"][1]["color"], "#ff0000ff");
    assert_eq!(after["items"][1]["sparkle"]["on"], true);
    assert_eq!(after["items"][0]["kind"], "hologram");
    assert_eq!(after["lines"][0]["mood"], "calm");
    assert_eq!(after["weather"], "rain");
    assert_eq!(after["bookmark"]["note"], "exam");
    assert_eq!(after["paper"]["texture"], "linen");
}

#[test]
fn a_margin_line_can_be_added_to_a_page_and_taken_away() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let starting: Value = serde_json::from_str(&example("lined-with-margin.json")).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let set = |json: &str| Change::Set { field: "paper".into(), json: Some(json.into()) };

    library.change(page.id(), vec![set(&starting["paper"].to_string())]);
    let library = reopen(library, &folder);
    let after: Value = serde_json::from_str(&library.page(page.id()).unwrap().to_json()).unwrap();
    assert_eq!(after["paper"], starting["paper"]);

    library.change(page.id(), vec![set(PAPER)]);
    let after: Value = serde_json::from_str(&reopen(library, &folder).page(page.id()).unwrap().to_json()).unwrap();
    assert_eq!(after["paper"], serde_json::from_str::<Value>(PAPER).unwrap());
}

#[test]
fn numbers_and_text_keep_their_exact_spelling() {
    let odd = r#"{"kind":"new","big":123456789012345678901234567890,"tiny":1.10e-400,"text":" a \" b\\","slash":"\/","no":null}"#;
    let page = blank().to_json().replace(r#""items":[]"#, &format!(r#""items":[ {odd} ]"#));
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = Page::parse(&page).unwrap();
    keep(&library, &page).unwrap();
    let saved = library.page(page.id()).unwrap().list(List::Items)[0].json().to_owned();
    for field in
        [r#""big":123456789012345678901234567890"#, r#""tiny":1.10e-400"#, r#"" a \" b\\""#, r#""\/""#, r#""no":null"#]
    {
        assert!(saved.contains(field), "{field} was lost from {saved}");
    }
}

#[test]
fn a_page_from_a_newer_nibla_opens_but_never_changes() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let id = Uuid::new_v4();
    let json = format!(r#"{{"format":"nibla.page","id":"{id}","layers":[[1.50]],"version":2}}"#);
    let page = Page::parse(&json).unwrap();
    assert!(page.is_newer());
    keep(&library, &page).unwrap();
    library.change(id, vec![add(&stroke(), Place::End)]);
    let library = {
        library.save().unwrap();
        assert!(matches!(library.take_rejected()[0].why, Error::NewerPage));
        reopen(library, &folder)
    };
    assert_eq!(library.page(id).unwrap().to_json(), json);
}

#[test]
fn erasing_part_of_a_stroke_keeps_the_pieces_in_its_place() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let [back, middle, front, left, right] = [(); 5].map(|_| stroke());
    library.change(page.id(), [&back, &middle, &front].map(|s| add(s, Place::End)).to_vec());
    let was = middle.id().unwrap();
    let gone = Change::Remove { list: List::Items, id: was };
    library.change(page.id(), vec![add(&right, Place::After(was)), add(&left, Place::After(was)), gone]);
    let library = reopen(library, &folder);
    let expected: Vec<Uuid> = [&back, &left, &right, &front].map(|s| s.id().unwrap()).to_vec();
    assert_eq!(ids(&library.page(page.id()).unwrap()), expected);
}

#[test]
fn a_group_of_changes_is_saved_whole_or_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let (good, bad, after) = (stroke(), stroke(), stroke());
    library.change(page.id(), vec![add(&good, Place::End)]);
    let missing = Uuid::new_v4();
    let group = vec![add(&bad, Place::End), Change::Remove { list: List::Items, id: missing }];
    library.change(page.id(), group.clone());
    library.change(page.id(), vec![add(&after, Place::End)]);
    library.save().unwrap();

    let rejected = library.take_rejected();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].changes, group, "the ink must come back to the app");
    assert!(matches!(rejected[0].why, Error::NoSuchEntry(id) if id == missing));
    assert!(library.take_rejected().is_empty());
    assert_eq!(ids(&library.page(page.id()).unwrap()), [good.id().unwrap(), after.id().unwrap()]);
}

#[test]
fn changes_that_make_no_sense_are_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let there = stroke();
    library.change(page.id(), vec![add(&there, Place::End)]);
    let set = |field: &str, json: Option<&str>| Change::Set { field: field.into(), json: json.map(Into::into) };
    let nonsense = [
        add(&there, Place::End),
        add(&stroke(), Place::After(Uuid::new_v4())),
        add(&Entry::parse(r#"{"kind":"new"}"#).unwrap(), Place::End),
        Change::Replace { list: List::Items, entry: stroke() },
        Change::Add { list: List::Lines, entry: there.clone(), place: Place::End },
        add(&there.with("id", &format!("\"{}\"", page.id())).unwrap(), Place::End),
        Change::Replace { list: List::Items, entry: there.with("width", "0").unwrap() },
        add(&stroke().with("points", r#"{"x":[1,2],"y":[1],"t":[0,1]}"#).unwrap(), Place::End),
        add(&stroke().with("points", r#"{"x":[1],"x":[2],"y":[1],"t":[0]}"#).unwrap(), Place::End),
        set("id", Some("1")),
        set("items", Some("[]")),
        set("paper", None),
        set("weather", Some("{oops")),
    ];
    let count = nonsense.len();
    for change in nonsense {
        library.change(page.id(), vec![change]);
    }
    library.change(Uuid::new_v4(), vec![add(&stroke(), Place::End)]);
    library.save().unwrap();
    assert_eq!(library.take_rejected().len(), count + 1);
    assert_eq!(library.page(page.id()).unwrap().list(List::Items), [there]);
}

#[test]
fn broken_pages_are_refused() {
    let good = blank().to_json();
    Page::parse(&good).unwrap();
    let id = blank().id();
    let twice = format!(r#""items":[{{"id":"{id}"}},{{"id":"{id}"}}]"#);
    for (from, to) in [
        ("nibla.page", "other.page"),
        (r#""version":1"#, r#""version":0"#),
        (r#""version":1"#, r#""version":1.5"#),
        (r#""version":1"#, r#""version":0.99999999999999999999"#),
        (r#""version":1"#, r#""version":99999999999999999999"#),
        (r#""lines":[]"#, r#""lines":{}"#),
        (r#""lines":[],"#, ""),
        (r#""lines":[]"#, r#""lines":[3]"#),
        (r#""items":[]"#, &twice),
        (r#""items":[]"#, r#""items":[{"id":1}],"items":[]"#),
        (r#""items":[]"#, r#""items":[{"a":1,"a":2}]"#),
        ("}", ""),
    ] {
        let bad = good.replace(from, to);
        assert_ne!(bad, good, "{from} isn't in the page");
        assert!(matches!(Page::parse(&bad), Err(Error::Broken(_))), "accepted {to}");
    }
}

/// Each case would open, but then every change to one of its entries would be rejected.
#[test]
fn a_page_whose_entries_share_an_id_is_refused() {
    let page = blank();
    let id = Uuid::new_v4();
    let entry = format!(r#"{{"id":"{id}"}}"#);
    let image = format!(r#"{{"kind":"image","id":"{id}"}}"#);
    let drawn = format!(r#"{{"kind":"line","line":"{id}"}}"#);
    let with = |items: &str, lines: &str, hints: &str| {
        page.to_json()
            .replace(r#""items":[]"#, &format!(r#""items":[{items}]"#))
            .replace(r#""lines":[]"#, &format!(r#""lines":[{lines}]"#))
            .replace(r#""hints":[]"#, &format!(r#""hints":[{hints}]"#))
    };
    for (items, lines, hints, why) in [
        (image.as_str(), "", entry.as_str(), "items and hints"),
        (image.as_str(), entry.as_str(), "", "items and lines"),
        ("", entry.as_str(), entry.as_str(), "lines and hints"),
        (image.as_str(), entry.as_str(), entry.as_str(), "items and lines"),
        // A typed line may share its id with its line of math, but not with a hint.
        (drawn.as_str(), "", entry.as_str(), "items and hints"),
        (drawn.as_str(), entry.as_str(), entry.as_str(), "items and hints"),
    ] {
        let expected = Error::Broken(format!("{why} both hold {id}"));
        assert_eq!(Page::parse(&with(items, lines, hints)), Err(expected));
    }
    let own = format!(r#"{{"id":"{}"}}"#, page.id());
    for (items, lines, hints) in [(own.as_str(), "", ""), ("", own.as_str(), ""), ("", "", own.as_str())] {
        let result = Page::parse(&with(items, lines, hints));
        assert!(matches!(result, Err(Error::Broken(_))), "an entry may not have the page's own id");
    }
    Page::parse(&with(&drawn, &entry, "")).expect("a typed line and the item that draws it share an id");
}

#[test]
fn every_entry_of_an_imported_page_can_be_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../formats/examples");
    let mut replaced = 0;
    for file in std::fs::read_dir(examples).unwrap() {
        let Ok(page) = Page::parse(&std::fs::read_to_string(file.unwrap().path()).unwrap()) else { continue };
        keep(&library, &page).unwrap();
        for list in [List::Items, List::Lines, List::Hints] {
            for entry in page.list(list) {
                if entry.id().is_some() {
                    let entry = entry.with("seen", "true").unwrap();
                    library.change(page.id(), vec![Change::Replace { list, entry }]);
                    replaced += 1;
                }
            }
        }
    }
    library.save().unwrap();
    assert!(replaced >= 40, "only {replaced} entries were tried");
    assert_eq!(library.take_rejected().len(), 0);
}

#[test]
fn the_same_page_cannot_be_added_twice() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    assert!(matches!(keep(&library, &page), Err(Error::PageExists(id)) if id == page.id()));
    assert_eq!(library.contents(None).unwrap().len(), 1);
    assert!(matches!(library.page(Uuid::new_v4()), Err(Error::NoSuchPage(_))));
}

/// A blank page last changed at this moment, in milliseconds since 1970.
fn blank_changed_at(time: u64) -> Page {
    let mut json: Value = serde_json::from_str(&blank().to_json()).unwrap();
    json["changed"] = time.into();
    Page::parse(&json.to_string()).unwrap()
}

fn changed(library: &Library, page: &Page) -> u64 {
    library.page(page.id()).unwrap().field("changed").unwrap().parse().unwrap()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn changing_a_page_always_raises_its_changed_time() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let old = blank_changed_at(100_000_000_000);
    let future = 9_000_000_000_000_000;
    let ahead = blank_changed_at(future);
    for page in [&old, &ahead] {
        keep(&library, page).unwrap();
        library.change(page.id(), vec![add(&stroke(), Place::End)]);
    }
    assert!(changed(&library, &old) > 1_700_000_000_000);
    // This used to expect `future` itself. But then the page's picture, which the app
    // redraws only when `changed` is different, would never show the new stroke.
    assert_eq!(changed(&library, &ahead), future + 1);
}

/// A clock that was set back an hour looks the same as a page changed an hour from now.
#[test]
fn every_edit_raises_changed_after_the_clock_is_set_back() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank_changed_at(now() + 3_600_000);
    let notebook = keep(&library, &page).unwrap();
    let mut last = changed(&library, &page);
    for _ in 0..10 {
        library.change(page.id(), vec![add(&stroke(), Place::End)]);
        let time = changed(&library, &page);
        assert!(time > last, "{time} is not after {last}");
        assert_eq!(library.pages(notebook).unwrap()[0].changed, time);
        last = time;
    }

    // Edits that are saved in the same millisecond each count too.
    for _ in 0..10 {
        library.change(page.id(), vec![add(&stroke(), Place::End)]);
    }
    assert_eq!(changed(&library, &page), last + 10);

    // Deleting and restoring a page doesn't change how it looks, and later edits still count.
    library.delete_pages(&[page.id()]).unwrap();
    library.restore_pages(&[page.id()]).unwrap();
    assert_eq!(changed(&library, &page), last + 10);
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    assert_eq!(changed(&library, &page), last + 11);
}

#[test]
fn changed_follows_the_clock_again_once_it_catches_up() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let ahead = now() + 300;
    let page = blank_changed_at(ahead);
    keep(&library, &page).unwrap();
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    library.save().unwrap();
    while now() <= ahead + 100 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let before = now();
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    let time = changed(&library, &page);
    assert!(before <= time && time <= now(), "{time} is not the real time");
}

#[test]
fn changed_never_grows_past_what_the_format_allows() {
    let largest = 9_007_199_254_740_991;
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank_changed_at(largest);
    keep(&library, &page).unwrap();
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    let saved = library.page(page.id()).unwrap();
    assert_eq!(saved.list(List::Items).len(), 1);
    Page::parse(&saved.to_json()).expect("a page that was saved can always be imported");
}

#[test]
fn strokes_are_saved_as_differences_and_read_back() {
    let entry = stroke();
    let json: Value = serde_json::from_str(entry.json()).unwrap();
    assert_eq!(json["kind"], "stroke");
    assert_eq!(json["points"]["x"], serde_json::json!([9000, 210, -10]));
    assert_eq!(Stroke::from_entry(&entry).unwrap().to_entry().unwrap(), entry);
}

#[test]
fn impossible_strokes_are_refused() {
    let good = Stroke::from_entry(&stroke()).unwrap();
    let with = |channel, values: Vec<i64>| {
        let mut bad = good.clone();
        bad.points.insert(channel, values);
        bad
    };
    let mut no_time = good.clone();
    no_time.points.remove(&Channel::T);
    for bad in [
        no_time,
        with(Channel::Force, vec![1, 2]),
        with(Channel::Force, vec![1, 2, 1001]),
        with(Channel::T, vec![1, 2, 3]),
        with(Channel::T, vec![0, 3, 2]),
        Stroke { color: "#FF0000ff".into(), ..good.clone() },
        Stroke { color: "red".into(), ..good.clone() },
        Stroke { width: 0, ..good.clone() },
        Stroke { tool: "crayon".into(), ..good.clone() },
    ] {
        assert!(matches!(bad.to_entry(), Err(Error::Broken(_))), "accepted {bad:?}");
    }
    let huge = format!(r#"{{"x":[{0},{0}],"y":[0,0],"t":[0,0]}}"#, i64::MAX);
    assert!(Stroke::from_entry(&stroke().with("points", &huge).unwrap()).is_err());
}

#[test]
fn a_typed_line_shares_its_id_with_the_item_that_draws_it() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let newer = Page::parse(&example("from-a-newer-app.json")).unwrap();
    let line = &newer.list(List::Lines)[0];
    let drawn = &newer.list(List::Items)[2];
    let add_line = Change::Add { list: List::Lines, entry: line.clone(), place: Place::End };
    for changes in [vec![add_line.clone(), add(drawn, Place::End)], vec![add(drawn, Place::End), add_line]] {
        let page = blank();
        keep(&library, &page).unwrap();
        library.change(page.id(), changes);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        assert_eq!(library.page(page.id()).unwrap().list(List::Lines).len(), 1);

        // Once the item is something else, the two may no longer share an id.
        let id = drawn.id().unwrap();
        let image = Entry::parse(&format!(r#"{{"kind":"image","id":"{id}"}}"#)).unwrap();
        library.change(page.id(), vec![Change::Replace { list: List::Items, entry: image }]);
        library.save().unwrap();
        assert_eq!(library.take_rejected()[0].why, Error::EntryExists(id));
    }
}

#[test]
fn moving_a_stroke_keeps_what_a_newer_nibla_added() {
    let points = r#"{"x":[5,1],"y":[5,1],"t":[0,4],"hover":[7,1]}"#;
    let old = stroke().with("points", points).unwrap().with("sparkle", "true").unwrap();
    let mut moved = Stroke::from_entry(&old).unwrap();
    moved.points.insert(Channel::X, vec![100, 101]);
    let new: Value = serde_json::from_str(moved.update(&old).unwrap().json()).unwrap();
    assert_eq!(new["points"]["x"], serde_json::json!([100, 1]));
    assert_eq!(new["points"]["hover"], serde_json::json!([7, 1]));
    assert_eq!(new["sparkle"], true);

    // With another point, the old hover values no longer line up.
    for (channel, value) in [(Channel::X, 102), (Channel::Y, 9), (Channel::T, 8)] {
        moved.points.get_mut(&channel).unwrap().push(value);
    }
    let longer: Value = serde_json::from_str(moved.update(&old).unwrap().json()).unwrap();
    assert_eq!(longer["points"]["hover"], Value::Null);
    assert!(moved.update(&stroke()).is_err(), "it must not turn one stroke into another");
}

#[test]
fn a_whole_number_may_be_written_as_a_decimal() {
    let page = Page::parse(&blank().to_json().replace(r#""version":1"#, r#""version":1.0"#)).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    keep(&library, &page).unwrap();
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    assert_eq!(library.page(page.id()).unwrap().list(List::Items).len(), 1);
}

/// Makes thousands of random edits and compares the page with a plain list
/// after each batch. Many land in the same spot, so places run out and are respaced.
#[test]
fn random_edits_match_a_plain_list() {
    let folder = tempfile::tempdir().unwrap();
    let mut library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let mut model: Vec<Entry> = vec![];
    let mut seed: u64 = 7;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    for round in 0..3000 {
        let entry = stroke();
        let change = match random(10) {
            0..=1 if !model.is_empty() => {
                let id = model.remove(random(model.len())).id().unwrap();
                Change::Remove { list: List::Items, id }
            }
            2..=3 if !model.is_empty() => {
                let i = random(model.len());
                model[i] = model[i].with("width", &(1 + random(900)).to_string()).unwrap();
                Change::Replace { list: List::Items, entry: model[i].clone() }
            }
            4 => {
                model.insert(0, entry.clone());
                add(&entry, Place::Start)
            }
            5..=7 if !model.is_empty() => {
                let i = random(model.len().min(3));
                model.insert(i + 1, entry.clone());
                add(&entry, Place::After(model[i].id().unwrap()))
            }
            _ => {
                model.push(entry.clone());
                add(&entry, Place::End)
            }
        };
        library.change(page.id(), vec![change]);
        if round % 250 == 0 {
            library = reopen(library, &folder);
            assert_eq!(library.page(page.id()).unwrap().list(List::Items), model);
        }
    }
    assert_eq!(library.page(page.id()).unwrap().list(List::Items), model);
    assert!(library.take_rejected().is_empty());
}

/// A small random number generator, so that a failing run can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as i64
    }

    /// The same whole number, written in one of the ways JSON allows.
    fn spell(&mut self, number: i64) -> String {
        let sign = if number < 0 { "-" } else { "" };
        let digits = number.unsigned_abs().to_string();
        match self.below(8) {
            0 => format!("{number}.0"),
            1 => format!("{number}.000"),
            2 => format!("{number}e0"),
            3 if number != 0 => format!("{number}0E-1"),
            4 => format!("{sign}{}.{}0e{}", &digits[..1], &digits[1..], digits.len() - 1),
            5 => {
                let short = digits.trim_end_matches('0');
                if short.is_empty() {
                    return "-0.0".into();
                }
                format!("{sign}{short}e+{}", digits.len() - short.len())
            }
            _ => number.to_string(),
        }
    }

    fn pick<'a>(&mut self, choices: &[&'a str]) -> &'a str {
        choices[self.below(choices.len() as i64) as usize]
    }

    fn color(&mut self) -> String {
        format!("#{:08x}", self.below(1 << 32))
    }

    /// A list of values as differences, each value between these limits.
    fn channel(&mut self, count: usize, low: i64, high: i64) -> (Vec<i64>, String) {
        let mut values = vec![];
        let mut steps = vec![];
        let mut last = 0;
        for _ in 0..count {
            let value = low + self.below(high - low + 1);
            steps.push(self.spell(value - last));
            values.push(value);
            last = value;
        }
        (values, format!("[{}]", steps.join(",")))
    }

    /// A stroke as JSON, and the values it holds.
    fn stroke(&mut self) -> (String, Stroke) {
        let count = 1 + self.below(6) as usize;
        let mut points = BTreeMap::new();
        let mut json = vec![];
        for (channel, name, low, high) in [
            (Channel::X, "x", -1_000_000_000, 1_000_000_000),
            (Channel::Y, "y", -1_000_000_000, 1_000_000_000),
            (Channel::Force, "force", 0, 1000),
            (Channel::Altitude, "altitude", 0, 90),
            (Channel::Azimuth, "azimuth", 0, 359),
            (Channel::Roll, "roll", -180, 180),
            (Channel::Width, "width", 0, 1_000_000_000),
        ] {
            let required = name == "x" || name == "y";
            if required || self.below(2) == 0 {
                let (values, steps) = self.channel(count, low, high);
                points.insert(channel, values);
                json.push(format!(r#""{name}":{steps}"#));
            }
        }
        // Time starts at 0 and never goes back.
        let (mut time, mut times, mut steps) = (0, vec![0], vec![self.spell(0)]);
        for _ in 1..count {
            let step = self.below(1000);
            time += step;
            times.push(time);
            steps.push(self.spell(step));
        }
        points.insert(Channel::T, times);
        json.push(format!(r#""t":[{}]"#, steps.join(",")));
        let stroke = Stroke {
            id: Uuid::new_v4(),
            tool: self.pick(&["pen", "highlighter"]).into(),
            color: self.color(),
            width: 1 + self.below(1_000_000_000),
            dash: self.pick(&["solid", "dashed", "dotted", "dashdot"]).into(),
            start: self.below(9_007_199_254_740_992) as u64,
            points,
        };
        let text = format!(
            r#"{{"kind":"stroke","id":"{}","tool":"{}","color":"{}","width":{},"dash":"{}","start":{},"points":{{{}}}}}"#,
            stroke.id,
            stroke.tool,
            stroke.color,
            self.spell(stroke.width),
            stroke.dash,
            self.spell(stroke.start as i64),
            json.join(","),
        );
        (text, stroke)
    }

    /// A size and a paper that go together.
    fn size_and_paper(&mut self) -> (String, String) {
        let width = 2 + self.below(999_999_999);
        let height = 1 + self.below(1_000_000_000);
        let endless = self.below(3) == 0;
        let size = if endless {
            "null".to_string()
        } else {
            format!(r#"{{"width":{},"height":{}}}"#, self.spell(width), self.spell(height))
        };
        if !endless && self.below(3) == 0 {
            let file: String = (0..8).map(|_| format!("{:08x}", self.below(1 << 32))).collect();
            let page = 1 + self.below(1000);
            return (size, format!(r#"{{"kind":"file","file":"{file}","page":{}}}"#, self.spell(page)));
        }
        let pattern = self.pick(&["blank", "lined", "grid", "dotted"]);
        let mut paper = format!(r#""kind":"plain","color":"{}","pattern":"{pattern}""#, self.color());
        if pattern != "blank" {
            let spacing = 1 + self.below(1_000_000_000);
            paper += &format!(r#","patternColor":"{}","spacing":{}"#, self.color(), self.spell(spacing));
        }
        if !endless && self.below(2) == 0 {
            let x = 1 + self.below(width - 1);
            paper += &format!(r#","margin":{{"x":{},"color":"{}"}}"#, self.spell(x), self.color());
        }
        (size, format!("{{{paper}}}"))
    }
}

/// Pages made by the rules of `formats/page.schema.json` and `formats/validate.mjs`. When
/// this was written, the validator accepted all 500 too.
#[test]
fn every_page_that_follows_the_format_is_accepted() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let mut random = Random(5);
    let mut pages = vec![];
    let mut expected = vec![];
    for _ in 0..500 {
        let (size, paper) = random.size_and_paper();
        Page::blank(&size, &paper).unwrap_or_else(|why| panic!("{why}: {size} {paper}"));
        let mut strokes = vec![];
        let mut items = vec![];
        for _ in 0..random.below(4) {
            let (json, stroke) = random.stroke();
            items.push(json);
            strokes.push(stroke);
        }
        let created = random.below(9_007_199_254_740_990);
        let json = format!(
            r#"{{"format":"nibla.page","version":{},"id":"{}","created":{},"changed":{},"size":{size},"paper":{paper},"items":[{}],"lines":[],"hints":[]}}"#,
            random.spell(1),
            Uuid::new_v4(),
            random.spell(created),
            random.spell(created + 1),
            items.join(","),
        );
        pages.push(Page::parse(&json).unwrap_or_else(|why| panic!("{why}: {json}")));
        expected.push((size, paper, strokes));
    }
    library.new_notebook("Random", None, None, &pages).unwrap();
    for (page, (size, paper, strokes)) in pages.iter().zip(&expected) {
        let mut changes = vec![
            Change::Set { field: "size".into(), json: Some(size.clone()) },
            Change::Set { field: "paper".into(), json: Some(paper.clone()) },
        ];
        for (entry, stroke) in page.list(List::Items).iter().zip(strokes) {
            assert_eq!(&Stroke::from_entry(entry).unwrap(), stroke);
            changes.push(Change::Replace { list: List::Items, entry: entry.with("seen", "true").unwrap() });
        }
        library.change(page.id(), changes);
    }
    library.save().unwrap();
    let rejected = library.take_rejected();
    assert!(rejected.is_empty(), "{rejected:?}");
    // The numbers are kept as they were written.
    for (page, (size, paper, _)) in pages.iter().zip(&expected) {
        let saved = library.page(page.id()).unwrap();
        assert_eq!((saved.field("size"), saved.field("paper")), (Some(size.as_str()), Some(paper.as_str())));
    }
}

#[test]
fn a_strokes_numbers_may_be_written_any_way_json_allows() {
    let spelled = |number: &str| Stroke::from_entry(&stroke().with("width", number).unwrap()).map(|s| s.width);
    for (json, width) in [
        ("140", 140),
        ("140.0", 140),
        ("1e3", 1000),
        ("1E+3", 1000),
        ("1.4e2", 140),
        ("1400e-1", 140),
        ("1000000000.000", 1_000_000_000),
        ("0.0000000001e10", 1),
    ] {
        assert_eq!(spelled(json), Ok(width), "{json}");
    }
    for json in [
        "140.5",
        "1e-1",
        "0",
        "-0.0",
        "0e99999999999999999999999",
        "-140",
        "1000000001",
        "1e10",
        "1e400",
        "1e99999999999999999999999",
        "1e-99999999999999999999999",
        "99999999999999999999999999999999999999999999999999",
        "140.00000000000000000000000000000000000000000000001",
        r#""140""#,
        "null",
        "[140]",
        "true",
    ] {
        assert!(matches!(spelled(json), Err(Error::Broken(_))), "accepted {json}");
    }

    // Zero is fine for a time or a position, however it is written.
    let points = r#"{"x":[-0.0,1e3,-5.0],"y":[-0,0e9,0.0],"t":[-0.0,4.0,0]}"#;
    let odd = stroke().with("points", points).unwrap().with("start", "-0.0").unwrap();
    let read = Stroke::from_entry(&odd).unwrap();
    assert_eq!(read.start, 0);
    assert_eq!(read.points[&Channel::X], [0, 1000, 995]);
    assert_eq!(read.points[&Channel::Y], [0, 0, 0]);
    assert_eq!(read.points[&Channel::T], [0, 4, 4]);
    assert_eq!(Stroke::from_entry(&read.update(&odd).unwrap()).unwrap(), read);
    for points in [
        r#"{"x":[1.5],"y":[1],"t":[0]}"#,
        r#"{"x":[1e300],"y":[1],"t":[0]}"#,
        r#"{"x":["1"],"y":[1],"t":[0]}"#,
        r#"{"x":1,"y":[1],"t":[0]}"#,
        r#"{"x":[1.0,9223372036854775807],"y":[1,1],"t":[0,0]}"#,
    ] {
        let broken = stroke().with("points", points).unwrap();
        assert!(matches!(Stroke::from_entry(&broken), Err(Error::Broken(_))), "accepted {points}");
    }
}

#[test]
fn an_error_says_only_once_that_the_page_is_wrong() {
    for (field, json) in [
        ("width", "140.5"),
        ("points", r#"{"x":[1.5],"y":[1],"t":[0]}"#),
        ("points", r#"{"x":1,"y":[1],"t":[0]}"#),
        ("points", r#"{"x":[1],"x":[1],"y":[1],"t":[0]}"#),
        ("points", "3"),
    ] {
        let error = Stroke::from_entry(&stroke().with(field, json).unwrap()).unwrap_err().to_string();
        assert_eq!(error.matches("this isn't a valid Nibla page").count(), 1, "{error}");
    }
}

const SHEET: &str = r#"{"width":61200,"height":79200}"#;

/// Sizes and papers that the validator refuses. Each comes with a partner that is fine.
fn bad_looks() -> Vec<(String, String)> {
    let mut bad = vec![];
    for size in [
        "{}",
        "3",
        r#""letter""#,
        "[]",
        r#"{"width":61200}"#,
        r#"{"width":0,"height":1}"#,
        r#"{"width":-0.0,"height":1}"#,
        r#"{"width":1,"height":-1}"#,
        r#"{"width":1.5,"height":1}"#,
        r#"{"width":1,"height":1000000001}"#,
        r#"{"width":1,"height":1e10}"#,
        r#"{"width":"1","height":1}"#,
        r#"{"width":null,"height":1}"#,
    ] {
        bad.push((size.to_string(), PAPER.to_string()));
    }
    let file = "0".repeat(64);
    for paper in [
        "null".to_string(),
        "{}".to_string(),
        r#""plain""#.to_string(),
        r##"{"color":"#ffffffff","pattern":"blank"}"##.to_string(),
        r##"{"kind":3,"color":"#ffffffff","pattern":"blank"}"##.to_string(),
        r##"{"kind":"plain","pattern":"blank"}"##.to_string(),
        r##"{"kind":"plain","color":"white","pattern":"blank"}"##.to_string(),
        r##"{"kind":"plain","color":"#FFFFFFFF","pattern":"blank"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"zigzag"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"lined"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"lined","patternColor":"#ffffffff"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"lined","spacing":2400}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"grid","patternColor":"red","spacing":2400}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"grid","patternColor":"#ffffffff","spacing":0}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","spacing":2400}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","patternColor":"#ffffffff"}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","margin":null}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","margin":{"x":5}}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","margin":{"x":0,"color":"#ffffffff"}}"##.to_string(),
        r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","margin":{"x":61200.0,"color":"#ffffffff"}}"##
            .to_string(),
        format!(r#"{{"kind":"file","file":"{file}"}}"#),
        format!(r#"{{"kind":"file","file":"{file}","page":0}}"#),
        format!(r#"{{"kind":"file","file":"{file}","page":1.5}}"#),
        format!(r#"{{"kind":"file","file":"{file}0","page":1}}"#),
        format!(r#"{{"kind":"file","file":"{}","page":1}}"#, "A".repeat(64)),
        r#"{"kind":"file","page":1}"#.to_string(),
    ] {
        bad.push((SHEET.to_string(), paper));
    }
    // An endless whiteboard can't have a file or a margin line.
    bad.push(("null".into(), format!(r#"{{"kind":"file","file":"{file}","page":1}}"#)));
    let margin = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","margin":{"x":5,"color":"#ffffffff"}}"##;
    bad.push(("null".into(), margin.into()));
    // JSON may write any letter as a code, and it's still the same word.
    bad.push(("null".into(), format!(r#"{{"kind":"\u0066ile","file":"{file}","page":1}}"#)));
    bad.push(("null".into(), margin.replace("plain", r"\u0070lain")));
    bad
}

#[test]
fn a_broken_size_or_paper_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let page = blank();
    keep(&library, &page).unwrap();
    let set = |field: &str, json: &str| Change::Set { field: field.into(), json: Some(json.into()) };
    let looks = bad_looks();
    for (size, paper) in &looks {
        assert!(matches!(Page::blank(size, paper), Err(Error::Broken(_))), "accepted {size} with {paper}");
        library.change(page.id(), vec![set("size", size), set("paper", paper)]);
        library.change(page.id(), vec![set("paper", paper), set("size", size)]);
    }
    library.save().unwrap();
    let rejected = library.take_rejected();
    assert_eq!(rejected.len(), looks.len() * 2);
    for rejected in rejected {
        assert!(matches!(rejected.why, Error::Broken(_)), "{:?}", rejected.why);
    }
    let after = library.page(page.id()).unwrap();
    assert_eq!((after.field("size"), after.field("paper")), (page.field("size"), page.field("paper")));
}

#[test]
fn size_and_paper_must_fit_together_after_an_edit_and_not_halfway() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let file = format!(r#"{{"kind":"file","file":"{}","page":2}}"#, "ab".repeat(32));
    let page = Page::blank("null", PAPER).unwrap();
    keep(&library, &page).unwrap();
    let set = |field: &str, json: &str| Change::Set { field: field.into(), json: Some(json.into()) };

    // Alone, the paper would leave an endless page with a file on it.
    library.change(page.id(), vec![set("paper", &file)]);
    library.save().unwrap();
    assert_eq!(library.take_rejected().len(), 1);
    // Together they are fine, in either order.
    library.change(page.id(), vec![set("paper", &file), set("size", SHEET)]);
    library.change(page.id(), vec![set("size", "null"), set("paper", PAPER)]);
    library.change(page.id(), vec![set("size", SHEET), set("paper", &file)]);
    library.save().unwrap();
    assert!(library.take_rejected().is_empty());
    // The page has a file now, so it can't become endless.
    library.change(page.id(), vec![set("size", "null")]);
    library.save().unwrap();
    assert_eq!(library.take_rejected().len(), 1);
    let after = library.page(page.id()).unwrap();
    assert_eq!((after.field("size"), after.field("paper")), (Some(SHEET), Some(file.as_str())));
}

#[test]
fn paper_from_a_newer_nibla_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let texture = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","texture":[1.50,{"a":null}]}"##;
    let folded = r#"{"width":61200,"height":79200,"fold":0.5}"#;
    for (size, paper) in [
        (SHEET, r#"{"kind":"hologram","depth":-1.5}"#),
        ("null", r#"{"kind":"hologram","margin":7}"#),
        (folded, texture),
    ] {
        let page = Page::blank(size, paper).unwrap();
        assert_eq!((page.field("size"), page.field("paper")), (Some(size), Some(paper)));
        let other = blank();
        library.new_notebook("Newer", None, None, &[page.clone(), other.clone()]).unwrap();
        let set = |field: &str, json: &str| Change::Set { field: field.into(), json: Some(json.into()) };
        library.change(other.id(), vec![set("size", size), set("paper", paper)]);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        for id in [page.id(), other.id()] {
            let saved = library.page(id).unwrap();
            assert_eq!((saved.field("size"), saved.field("paper")), (Some(size), Some(paper)));
        }
    }
}

/// The library used to store any size and paper. Those pages must still open, take ink,
/// and be put right one field at a time.
#[test]
fn a_page_stored_with_a_broken_paper_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let old = blank().to_json().replace(PAPER, "{}").replace(SHEET, r#"{"width":0}"#);
    assert_ne!(old, blank().to_json());
    let page = Page::parse(&old).expect("opening a page doesn't check its paper");
    keep(&library, &page).unwrap();
    let set = |field: &str, json: &str| Change::Set { field: field.into(), json: Some(json.into()) };
    library.change(page.id(), vec![add(&stroke(), Place::End)]);
    library.change(page.id(), vec![set("paper", PAPER)]);
    library.change(page.id(), vec![set("size", SHEET)]);
    library.save().unwrap();
    assert!(library.take_rejected().is_empty());
    let mended = library.page(page.id()).unwrap();
    assert_eq!((mended.field("size"), mended.field("paper")), (Some(SHEET), Some(PAPER)));
    assert_eq!(mended.list(List::Items).len(), 1);
}
