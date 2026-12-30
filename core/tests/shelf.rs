//! Folders, notebooks and page order.

use std::collections::BTreeMap;

use nibla_core::{Change, Entry, Error, Kind, Library, List, Page, PageListing, Place, Uuid};

const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

fn blank() -> Page {
    Page::blank("null", PAPER).unwrap()
}

fn start() -> (tempfile::TempDir, Library) {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    (folder, library)
}

fn names(library: &Library, folder: Option<Uuid>) -> Vec<String> {
    library.contents(folder).unwrap().into_iter().map(|listing| listing.name).collect()
}

fn ids_of(pages: Result<Vec<PageListing>, Error>) -> Vec<Uuid> {
    pages.unwrap().iter().map(|page| page.id).collect()
}

fn page_ids(library: &Library, notebook: Uuid) -> Vec<Uuid> {
    ids_of(library.pages(notebook))
}

#[test]
fn folders_go_inside_folders_and_keep_their_color() {
    let (folder, library) = start();
    let year = library.new_folder("Year 2", Some("#ff8800ff"), None).unwrap();
    let calc = library.new_folder("Calc 3", None, Some(year)).unwrap();
    let pages = [blank(), blank()];
    let notes = library.new_notebook("Week 1 📐", Some("#0000ffff"), Some(calc), &pages).unwrap();
    drop(library);

    let library = Library::open(folder.path()).unwrap();
    let home = library.contents(None).unwrap();
    assert_eq!((home.len(), home[0].id, home[0].kind), (1, year, Kind::Folder));
    assert_eq!(home[0].color.as_deref(), Some("#ff8800ff"));
    assert_eq!(library.contents(Some(year)).unwrap()[0].id, calc);
    let week = &library.contents(Some(calc)).unwrap()[0];
    assert_eq!((week.id, week.kind, week.pages, week.parent), (notes, Kind::Notebook, 2, Some(calc)));
    assert_eq!(week.name, "Week 1 📐");
    assert_eq!(page_ids(&library, notes), pages.each_ref().map(Page::id));
}

#[test]
fn renaming_and_recoloring_change_nothing_else() {
    let (_folder, library) = start();
    let page = blank();
    let id = library.new_notebook("Old", None, None, std::slice::from_ref(&page)).unwrap();
    library.rename(id, "New").unwrap();
    library.recolor(id, Some("#112233ff")).unwrap();
    let listing = library.listing(id).unwrap();
    assert_eq!((listing.name.as_str(), listing.color.as_deref()), ("New", Some("#112233ff")));
    library.recolor(id, None).unwrap();
    assert_eq!(library.listing(id).unwrap().color, None);
    assert_eq!(library.page(page.id()).unwrap(), page);

    assert!(matches!(library.rename(id, "  "), Err(Error::Broken(_))));
    assert!(matches!(library.recolor(id, Some("red")), Err(Error::Broken(_))));
    assert_eq!(library.rename(page.id(), "x"), Err(Error::NotInLibrary(page.id())));
    assert_eq!(library.listing(id).unwrap().name, "New");
}

#[test]
fn a_folder_cannot_go_inside_itself() {
    let (_folder, library) = start();
    let outer = library.new_folder("Outer", None, None).unwrap();
    let inner = library.new_folder("Inner", None, Some(outer)).unwrap();
    let other = library.new_folder("Other", None, None).unwrap();
    let notebook = library.new_notebook("Notes", None, None, &[]).unwrap();
    assert_eq!(library.move_to(&[outer], Some(outer)), Err(Error::IntoItself(outer)));
    // The whole move is refused, including the part that would have worked.
    assert_eq!(library.move_to(&[other, outer], Some(inner)), Err(Error::IntoItself(outer)));
    assert_eq!(library.move_to(&[other], Some(notebook)), Err(Error::WrongKind(notebook)));
    assert_eq!(names(&library, None), ["Notes", "Other", "Outer"]);
    library.move_to(&[inner, other], None).unwrap();
    library.move_to(&[outer, notebook], Some(inner)).unwrap();
    assert_eq!(names(&library, None), ["Inner", "Other"]);
    assert_eq!(names(&library, Some(inner)), ["Notes", "Outer"]);
}

#[test]
fn deleting_a_folder_and_restoring_it_brings_everything_back() {
    let (folder, library) = start();
    let outer = library.new_folder("Outer", None, None).unwrap();
    let inner = library.new_folder("Inner", None, Some(outer)).unwrap();
    let page = blank();
    let notes = library.new_notebook("Notes", None, Some(inner), std::slice::from_ref(&page)).unwrap();
    library.delete(&[outer]).unwrap();
    assert!(names(&library, None).is_empty());
    assert_eq!(library.listing(inner).unwrap().deleted, None);
    assert_eq!(library.contents(Some(inner)), Err(Error::Deleted(outer)));
    assert_eq!(library.rename(notes, "x"), Err(Error::Deleted(outer)));
    assert_eq!(library.move_to(&[notes], None), Err(Error::Deleted(outer)));
    assert_eq!(library.new_folder("x", None, Some(inner)), Err(Error::Deleted(outer)));
    assert_eq!(library.add_pages(notes, Place::End, &[blank()]), Err(Error::Deleted(outer)));
    let elsewhere = blank();
    library.new_notebook("Elsewhere", None, None, std::slice::from_ref(&elsewhere)).unwrap();
    assert_eq!(library.move_pages(&[elsewhere.id()], notes, Place::End), Err(Error::Deleted(outer)));
    assert_eq!(library.page(page.id()).unwrap(), page, "a deleted page can still be read");
    drop(library);

    let library = Library::open(folder.path()).unwrap();
    assert_eq!(library.deleted().unwrap().iter().map(|l| l.id).collect::<Vec<_>>(), [outer]);
    library.restore(&[outer]).unwrap();
    assert!(library.deleted().unwrap().is_empty());
    assert_eq!(names(&library, Some(inner)), ["Notes"]);
    assert_eq!(page_ids(&library, notes), [page.id()]);
}

#[test]
fn something_restored_from_a_deleted_folder_goes_home() {
    let (_folder, library) = start();
    let folder = library.new_folder("Folder", None, None).unwrap();
    let notes = library.new_notebook("Notes", None, Some(folder), &[]).unwrap();
    library.delete(&[notes]).unwrap();
    library.delete(&[folder]).unwrap();
    library.restore(&[notes]).unwrap();
    assert_eq!(names(&library, None), ["Notes"]);

    // Together, the notebook goes back where it was, whichever is named first.
    library.restore(&[folder]).unwrap();
    library.move_to(&[notes], Some(folder)).unwrap();
    library.delete(&[folder, notes]).unwrap();
    library.restore(&[notes, folder]).unwrap();
    assert_eq!(names(&library, Some(folder)), ["Notes"]);
}

#[test]
fn the_order_things_are_restored_in_does_not_matter() {
    let (_folder, library) = start();
    let top = library.new_folder("Top", None, None).unwrap();
    let folder = library.new_folder("Folder", None, Some(top)).unwrap();
    let notes = library.new_notebook("Notes", None, Some(folder), &[]).unwrap();
    for order in [[notes, folder], [folder, notes]] {
        library.delete(&[notes]).unwrap();
        library.delete(&[folder]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        library.delete(&[top]).unwrap();
        assert_eq!(library.deleted().unwrap()[0].id, top, "newest first");
        library.restore(&order).unwrap();
        // Top is still deleted, so the folder goes home and takes the notebook along.
        assert_eq!(names(&library, None), ["Folder"]);
        assert_eq!(names(&library, Some(folder)), ["Notes"]);
        library.restore(&[top]).unwrap();
        library.move_to(&[folder], Some(top)).unwrap();
    }
}

#[test]
fn choosing_a_folder_and_something_in_it_keeps_them_together() {
    let (_folder, library) = start();
    let target = library.new_folder("Target", None, None).unwrap();
    let folder = library.new_folder("Folder", None, None).unwrap();
    let notes = library.new_notebook("Notes", None, Some(folder), &[]).unwrap();
    library.move_to(&[notes, folder, folder], Some(target)).unwrap();
    assert_eq!(names(&library, Some(target)), ["Folder"]);
    library.delete(&[folder, notes]).unwrap();
    library.restore(&[folder]).unwrap();
    assert_eq!(names(&library, Some(folder)), ["Notes"]);
}

#[test]
fn a_deleted_notebook_can_be_restored_from_inside_a_deleted_folder() {
    let (_folder, library) = start();
    let folder = library.new_folder("Folder", None, None).unwrap();
    let notes = library.new_notebook("Notes", None, Some(folder), &[]).unwrap();
    library.delete(&[folder]).unwrap();
    // It was never deleted itself, but asking for it back must still show it.
    library.restore(&[notes]).unwrap();
    assert_eq!(names(&library, None), ["Notes"]);
}

#[test]
fn ink_written_to_a_deleted_page_is_still_saved() {
    let (_folder, library) = start();
    let page = blank();
    let notes = library.new_notebook("Notes", None, None, std::slice::from_ref(&page)).unwrap();
    library.delete(&[notes]).unwrap();
    let entry = Entry::parse(&format!(r#"{{"kind":"new","id":"{}"}}"#, Uuid::new_v4())).unwrap();
    library.change(page.id(), vec![Change::Add { list: List::Items, entry, place: Place::End }]);
    library.save().unwrap();
    library.restore(&[notes]).unwrap();
    assert_eq!(library.page(page.id()).unwrap().list(List::Items).len(), 1);
    assert!(library.take_rejected().is_empty());
}

#[test]
fn adding_pages_happens_whole_or_not_at_all() {
    let (_folder, library) = start();
    let first = blank();
    let notes = library.new_notebook("Notes", None, None, std::slice::from_ref(&first)).unwrap();
    let again = [blank(), first.clone()];
    assert_eq!(library.add_pages(notes, Place::Start, &again), Err(Error::PageExists(first.id())));
    assert_eq!(library.new_notebook("Copy", None, None, &again), Err(Error::PageExists(first.id())));
    assert_eq!(page_ids(&library, notes), [first.id()]);
    assert_eq!(names(&library, None), ["Notes"]);
    let missing = Uuid::new_v4();
    assert_eq!(library.add_pages(notes, Place::After(missing), &[blank()]), Err(Error::NoSuchPage(missing)));
}

#[test]
fn a_deleted_page_comes_back_to_its_place() {
    let (_folder, library) = start();
    let pages = [(); 4].map(|_| blank());
    let [a, b, c, d] = pages.each_ref().map(Page::id);
    let notes = library.new_notebook("Notes", None, None, &pages).unwrap();
    library.delete_pages(&[b, c, b]).unwrap();
    assert_eq!(page_ids(&library, notes), [a, d]);
    assert_eq!(ids_of(library.deleted_pages(notes)), [b, c]);
    assert_eq!(library.listing(notes).unwrap().pages, 2);
    assert_eq!(library.move_pages(&[b], notes, Place::End), Err(Error::Deleted(b)));
    library.restore_pages(&[c]).unwrap();
    assert_eq!(page_ids(&library, notes), [a, c, d]);

    library.delete(&[notes]).unwrap();
    assert_eq!(library.restore_pages(&[b]), Err(Error::Deleted(notes)));
}

#[test]
fn a_notebook_changed_when_its_newest_page_did_or_when_renamed() {
    let (_folder, library) = start();
    let aged = |time: u64| {
        let mut json: serde_json::Value = serde_json::from_str(&blank().to_json()).unwrap();
        json["changed"] = time.into();
        Page::parse(&json.to_string()).unwrap()
    };
    let future = [9_000_000_000_000, 8_000_000_000_000];
    let pages = future.map(aged);
    let notes = library.new_notebook("Notes", None, None, &pages).unwrap();
    assert_eq!(library.pages(notes).unwrap().iter().map(|page| page.changed).collect::<Vec<_>>(), future);
    let changed = || library.listing(notes).unwrap().changed;
    assert_eq!(changed(), future[0]);
    library.delete_pages(&[pages[0].id()]).unwrap();
    assert_eq!(changed(), future[1]);
    library.delete_pages(&[pages[1].id()]).unwrap();
    let before = changed();
    std::thread::sleep(std::time::Duration::from_millis(5));
    library.rename(notes, "New").unwrap();
    assert!(changed() > before);
}

/// A clock that was set back an hour looks the same as things changed an hour from now.
#[test]
fn renaming_and_recoloring_count_after_the_clock_is_set_back() {
    let (_folder, library) = start();
    let hour = 3_600_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let page_changed_at = |time: u64| {
        let mut json: serde_json::Value = serde_json::from_str(&blank().to_json()).unwrap();
        json["changed"] = time.into();
        Page::parse(&json.to_string()).unwrap()
    };
    // The page is newer than its notebook, so the listing shows the page's time.
    let page = page_changed_at(now + hour);
    let notes = library.new_notebook("Notes", None, None, std::slice::from_ref(&page)).unwrap();
    let folder = library.new_folder("Folder", None, None).unwrap();
    let changed = || library.listing(notes).unwrap().changed;
    let mut last = changed();
    assert_eq!(last, now + hour);
    let mut must_rise = |what: &str| {
        let time = changed();
        assert!(time > last, "{what}: {time} is not after {last}");
        last = time;
    };
    for i in 0..5 {
        library.rename(notes, &format!("Notes {i}")).unwrap();
        must_rise("rename");
        library.recolor(notes, Some("#112233ff")).unwrap();
        must_rise("recolor");
    }

    // These don't count as a change, but they must not turn the time back either.
    let before = changed();
    library.move_to(&[notes], Some(folder)).unwrap();
    assert_eq!(changed(), before);
    library.delete(&[notes]).unwrap();
    assert_eq!(changed(), before);
    library.restore(&[notes]).unwrap();
    assert_eq!(changed(), before);
    assert_eq!(library.contents(Some(folder)).unwrap()[0].changed, before);
    library.rename(notes, "Restored").unwrap();
    must_rise("rename after a restore");

    // Pages keep their own time, because their pictures are still right.
    assert_eq!(library.pages(notes).unwrap()[0].changed, now + hour);

    // Only pages that are in sight count.
    library.add_pages(notes, Place::End, &[page_changed_at(now + 2 * hour)]).unwrap();
    must_rise("a newer page");
    let newest = library.pages(notes).unwrap()[1].id;
    library.delete_pages(&[newest]).unwrap();
    let without = changed();
    library.rename(notes, "One page").unwrap();
    assert_eq!(changed(), without + 1);
}

#[test]
fn a_folder_without_pages_counts_every_rename_too() {
    let (place, library) = start();
    let folder = library.new_folder("Folder", None, None).unwrap();
    let ahead = library.listing(folder).unwrap().changed + 3_600_000;
    let db = rusqlite::Connection::open(place.path().join("library.sqlite")).unwrap();
    db.execute("UPDATE shelf SET changed = ?1", [ahead as i64]).unwrap();
    library.rename(folder, "New").unwrap();
    assert_eq!(library.listing(folder).unwrap().changed, ahead + 1);
    library.recolor(folder, None).unwrap();
    assert_eq!(library.listing(folder).unwrap().changed, ahead + 2);
}

#[test]
fn a_rename_never_goes_past_the_largest_time_the_format_allows() {
    let (_folder, library) = start();
    let largest: u64 = 9_007_199_254_740_991;
    let mut json: serde_json::Value = serde_json::from_str(&blank().to_json()).unwrap();
    json["changed"] = largest.into();
    let page = Page::parse(&json.to_string()).unwrap();
    let notes = library.new_notebook("Notes", None, None, &[page]).unwrap();
    library.rename(notes, "New").unwrap();
    let listing = library.listing(notes).unwrap();
    assert_eq!((listing.name.as_str(), listing.changed), ("New", largest));
}

#[test]
fn contents_are_sorted_by_name_whatever_the_case() {
    let (_folder, library) = start();
    for name in ["banana", "Cherry", "apple"] {
        library.new_folder(name, None, None).unwrap();
    }
    assert_eq!(names(&library, None), ["apple", "banana", "Cherry"]);
}

#[test]
fn several_pages_move_together_in_the_order_given() {
    let (_folder, library) = start();
    let pages = [(); 5].map(|_| blank());
    let [a, b, c, d, e] = pages.each_ref().map(Page::id);
    let notes = library.new_notebook("Notes", None, None, &pages).unwrap();
    library.move_pages(&[e, b], notes, Place::Start).unwrap();
    assert_eq!(page_ids(&library, notes), [e, b, a, c, d]);
    library.move_pages(&[d, e], notes, Place::After(a)).unwrap();
    assert_eq!(page_ids(&library, notes), [b, a, d, e, c]);
    assert!(matches!(library.move_pages(&[a, b], notes, Place::After(b)), Err(Error::Broken(_))));
    assert_eq!(page_ids(&library, notes), [b, a, d, e, c]);
}

#[test]
fn adding_thousands_of_pages_at_the_start_keeps_order_and_stays_quick() {
    let (_folder, library) = start();
    let old: Vec<Page> = (0..3000).map(|_| blank()).collect();
    let new: Vec<Page> = (0..3000).map(|_| blank()).collect();
    let notes = library.new_notebook("Notes", None, None, &old).unwrap();
    // Uses up most of the room at the start, so the pages have to be renumbered.
    for _ in 0..25 {
        library.add_pages(notes, Place::Start, &[blank()]).unwrap();
    }
    let started = std::time::Instant::now();
    library.add_pages(notes, Place::Start, &new).unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
    let ids = page_ids(&library, notes);
    assert!(ids[..3000].iter().eq(new.iter().map(Page::id).collect::<Vec<_>>().iter()));
    assert!(ids[3025..].iter().eq(old.iter().map(Page::id).collect::<Vec<_>>().iter()));
}

/// Moves, deletes and restores pages between three notebooks at random, and
/// compares them with plain lists. Many land in one spot, so places run out.
#[test]
fn random_page_moves_lose_nothing() {
    let (folder, mut library) = start();
    let mut seed: u64 = 11;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let pages: Vec<Page> = (0..60).map(|_| blank()).collect();
    let ids: Vec<Uuid> = pages.iter().map(Page::id).collect();
    let books: Vec<Uuid> = pages.chunks(20).map(|c| library.new_notebook("N", None, None, c).unwrap()).collect();
    // Each notebook's pages in order, with whether each is deleted.
    let mut model: Vec<Vec<(Uuid, bool)>> = ids.chunks(20).map(|c| c.iter().map(|id| (*id, false)).collect()).collect();
    for round in 0..3000 {
        let id = ids[random(ids.len())];
        let from = model.iter().position(|book| book.iter().any(|page| page.0 == id)).unwrap();
        let at = model[from].iter().position(|page| page.0 == id).unwrap();
        if model[from][at].1 {
            library.restore_pages(&[id]).unwrap();
            model[from][at].1 = false;
        } else if random(8) == 0 {
            library.delete_pages(&[id]).unwrap();
            model[from][at].1 = true;
        } else {
            model[from].remove(at);
            let to = random(3);
            let spot = random(model[to].len().min(2) + 1);
            let place = if spot == 0 { Place::Start } else { Place::After(model[to][spot - 1].0) };
            library.move_pages(&[id], books[to], place).unwrap();
            model[to].insert(spot, (id, false));
        }
        if round % 100 == 0 {
            drop(library);
            library = Library::open(folder.path()).unwrap();
            for (book, expected) in books.iter().zip(&model) {
                let part = |deleted| expected.iter().filter(|p| p.1 == deleted).map(|p| p.0).collect::<Vec<_>>();
                assert_eq!(page_ids(&library, *book), part(false));
                assert_eq!(ids_of(library.deleted_pages(*book)), part(true));
            }
        }
    }
}

/// Does the same with folders inside folders, and checks each against a simple map.
#[test]
fn random_folder_moves_lose_nothing() {
    #[derive(Clone)]
    struct Shelf {
        parent: Option<Uuid>,
        deleted: bool,
    }
    fn is_live(model: &BTreeMap<Uuid, Shelf>, id: Uuid) -> bool {
        !model[&id].deleted && model[&id].parent.is_none_or(|parent| is_live(model, parent))
    }
    fn is_inside(model: &BTreeMap<Uuid, Shelf>, id: Uuid, folder: Uuid) -> bool {
        id == folder || model[&id].parent.is_some_and(|parent| is_inside(model, parent, folder))
    }

    let (_folder, library) = start();
    let mut seed: u64 = 5;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let ids: Vec<Uuid> = (0..15).map(|i| library.new_folder(&format!("F{i}"), None, None).unwrap()).collect();
    let mut model: BTreeMap<Uuid, Shelf> = ids.iter().map(|id| (*id, Shelf { parent: None, deleted: false })).collect();
    for _ in 0..2000 {
        let id = ids[random(ids.len())];
        match random(6) {
            0 => {
                let expected = is_live(&model, id);
                assert_eq!(library.delete(&[id]).is_ok(), expected);
                model.get_mut(&id).unwrap().deleted |= expected;
            }
            1 | 2 => {
                library.restore(&[id]).unwrap();
                model.get_mut(&id).unwrap().deleted = false;
                if !is_live(&model, id) {
                    model.get_mut(&id).unwrap().parent = None;
                }
            }
            _ => {
                let parent = (random(5) > 0).then_some(ids[random(ids.len())]);
                let allowed = is_live(&model, id)
                    && parent.is_none_or(|parent| is_live(&model, parent) && !is_inside(&model, parent, id));
                assert_eq!(library.move_to(&[id], parent).is_ok(), allowed);
                if allowed {
                    model.get_mut(&id).unwrap().parent = parent;
                }
            }
        }
        for id in &ids {
            let listing = library.listing(*id).unwrap();
            assert_eq!((listing.parent, listing.deleted.is_some()), (model[id].parent, model[id].deleted));
        }
        let live = ids.iter().filter(|id| is_live(&model, **id) && model[*id].parent.is_none()).count();
        assert_eq!(library.contents(None).unwrap().len(), live);
    }
}
