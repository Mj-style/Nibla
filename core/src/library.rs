//! Autosave. Changes are saved on a thread of their own, so the pen never
//! waits for the disk.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use uuid::Uuid;

use crate::files::Files;
use crate::store::{Edit, Store, check_setting};
use crate::{Change, Error, Page, Result, page};

/// How long to wait before trying again when the device can't save.
const RETRY: Duration = Duration::from_secs(1);

/// After this many edits fail in a row, the device is the problem, not the pages.
const GIVE_UP: usize = 20;

/// Everything one person has stored in Nibla, kept in one folder.
///
/// [`Library::change`] returns at once and the change is saved moments later.
/// If the device is full, changes wait in memory and Nibla keeps trying.
pub struct Library {
    shared: Arc<Shared>,
    pub(crate) files: Files,
    saver: Option<JoinHandle<()>>,
}

/// Changes that can't be saved, handed back so that no ink vanishes silently.
///
/// With [`Error::Damaged`], the stored page is damaged, or saving to it met damage. The page
/// wasn't written to, and can only be read until the library is opened again. With any other
/// error the change made no sense, such as removing a stroke that isn't there, and the app has
/// a bug.
#[derive(Debug)]
pub struct Rejected {
    pub page: Uuid,
    pub changes: Vec<Change>,
    pub why: Error,
}

struct Shared {
    store: Mutex<Store>,
    queue: Mutex<Queue>,
    /// Signals both sides: new work for the saver, and news for whoever is waiting.
    news: Condvar,
}

#[derive(Default)]
struct Queue {
    /// Edits stay here, in order, until they're on the disk.
    waiting: VecDeque<Arc<Edit>>,
    /// Counts every edit ever sent. No waiting edit has a higher number.
    sent: u64,
    /// The saver is writing the edits up to this number right now, so they can't be
    /// touched. 0 when it isn't writing.
    saving_through: u64,
    /// Numbers of waiting edits that the store has already saved or rejected. They leave
    /// the queue when the batch ends. Until then, a reader must not make them again.
    settled: HashSet<u64>,
    /// Those of them that were rejected. Until the batch ends, `take_rejected` can't give
    /// them back yet, so a reader must still hear that something isn't saved.
    refused: HashSet<u64>,
    /// Counts failed attempts, so that `save` can tell when one fails.
    failures: u64,
    /// The newest edit that existed when the last failed attempt began.
    failed_through: u64,
    trouble: Option<Error>,
    /// Someone is waiting, so try again now.
    hurry: bool,
    closing: bool,
    rejected: Vec<Rejected>,
}

impl Queue {
    /// Puts an edit at the end, or in the place of an older one that changes the same things.
    /// Without this, rewriting one stroke on a full device would fill up the memory.
    ///
    /// `same_fate_as` is the number of the waiting edit that `has_same_fate` was asked about,
    /// if it said yes.
    fn add(&mut self, mut edit: Edit, same_fate_as: Option<u64>) {
        self.sent += 1;
        edit.number = self.sent;
        if let Some(i) = self.older_copy(&edit) {
            let older = &self.waiting[i];
            // Another thread may have swapped that edit since. But whatever took its place
            // has its number and its fate, so the answer still holds. If the answer was about
            // an edit that is gone, this one waits, and may still merge after a failed save.
            if same_fate_as == Some(older.number) {
                self.waiting[i] = take_over(older, edit);
                return;
            }
        }
        self.waiting.push_back(Arc::new(edit));
    }

    /// Finds a waiting edit that changes exactly the same things as this one.
    ///
    /// It must be the newest edit waiting for that page. If the new edit moved ahead of
    /// any other, ink could be lost: when ink goes from one stroke to another, the stroke
    /// that gives it away must never be saved before the one that gets it.
    fn older_copy(&self, edit: &Edit) -> Option<usize> {
        let i = self.waiting.iter().rposition(|waiting| waiting.page == edit.page)?;
        let older = &self.waiting[i];
        if older.number > self.saving_through && changes_the_same(older, edit) { Some(i) } else { None }
    }

    fn older_copy_of(&self, edit: &Edit) -> Option<Arc<Edit>> {
        self.older_copy(edit).map(|i| self.waiting[i].clone())
    }

    /// Everything waiting is saved in one go, so a slow disk can't fall behind.
    fn start_batch(&mut self) -> Vec<Arc<Edit>> {
        self.saving_through = self.sent;
        self.waiting.iter().cloned().collect()
    }

    /// Edits that could merge once it's known whether they share one fate. In each pair, the
    /// older one comes first, and no other edit to their page is in between.
    fn unchecked_copies(&self) -> Vec<(Arc<Edit>, Arc<Edit>)> {
        let mut newest: HashMap<Uuid, &Arc<Edit>> = HashMap::new();
        let mut unchecked = vec![];
        for edit in &self.waiting {
            if let Some(older) = newest.insert(edit.page, edit)
                && changes_the_same(older, edit)
            {
                unchecked.push((older.clone(), edit.clone()));
            }
        }
        unchecked
    }

    /// True if a change to this page was just rejected, but not handed back yet.
    fn is_refusing(&self, page: Uuid) -> bool {
        self.waiting.iter().any(|edit| edit.page == page && self.refused.contains(&edit.number))
    }

    /// The edits to a page that aren't on the disk yet, oldest first.
    fn unsaved(&self, page: Uuid) -> Vec<Arc<Edit>> {
        let mut unsaved = vec![];
        for edit in &self.waiting {
            if edit.page == page && !self.settled.contains(&edit.number) {
                unsaved.push(edit.clone());
            }
        }
        unsaved
    }

    /// `tried` is the newest edit that existed when the batch was started.
    fn end_batch(&mut self, outcome: Outcome, tried: u64) {
        self.waiting.retain(|edit| !outcome.finished.contains(&edit.number));
        self.rejected.extend(outcome.rejected);
        self.saving_through = 0;
        self.settled.clear();
        self.refused.clear();
        if outcome.trouble.is_some() {
            self.failures += 1;
            self.failed_through = tried;
            self.merge_copies(&outcome.same_fate);
        }
        self.trouble = outcome.trouble;
    }

    /// Edits that arrived during a save couldn't merge with the ones being written. If
    /// the save failed, they can now. Otherwise each failed try would leave a copy behind.
    ///
    /// `same_fate` holds the numbers of the pairs that may merge, the older one first.
    fn merge_copies(&mut self, same_fate: &HashSet<(u64, u64)>) {
        // For each page, where its newest edit is in `kept`, and the number that edit had.
        let mut newest: HashMap<Uuid, (usize, u64)> = HashMap::new();
        let mut kept: VecDeque<Arc<Edit>> = VecDeque::new();
        for edit in std::mem::take(&mut self.waiting) {
            let (page, number) = (edit.page, edit.number);
            let mut place = None;
            if let Some(&(i, older)) = newest.get(&page)
                && same_fate.contains(&(older, number))
            {
                place = Some(i);
            }
            let Some(i) = place else {
                newest.insert(page, (kept.len(), number));
                kept.push_back(edit);
                continue;
            };
            match Arc::try_unwrap(edit) {
                Ok(edit) => {
                    kept[i] = take_over(&kept[i], edit);
                    newest.insert(page, (i, number));
                }
                // Someone still holds it, so it stays as it is until the next try.
                Err(edit) => {
                    newest.insert(page, (kept.len(), number));
                    kept.push_back(edit);
                }
            }
        }
        self.waiting = kept;
    }
}

/// The new edit gets the old one's number too, so the numbers stay in order and `save`
/// still waits for it.
fn take_over(older: &Edit, mut newer: Edit) -> Arc<Edit> {
    newer.number = older.number;
    Arc::new(newer)
}

/// True if two edits replace the same entries and set the same fields, in the same order.
/// The newer one then leaves nothing of the older one. Adding and removing never count,
/// because doing those twice is not the same as doing them once.
///
/// This is quick, so it may be asked while holding the queue.
fn changes_the_same(older: &Edit, newer: &Edit) -> bool {
    if older.changes.is_empty() || older.changes.len() != newer.changes.len() {
        return false;
    }
    for (one, other) in older.changes.iter().zip(&newer.changes) {
        let is_same = match (one, other) {
            (Change::Replace { list, entry }, Change::Replace { list: other_list, entry: other_entry }) => {
                // The kind counts too, because only an item of the kind `line` may share its id.
                entry.id().is_some()
                    && list == other_list
                    && entry.id() == other_entry.id()
                    && entry.kind() == other_entry.kind()
            }
            (Change::Set { field, .. }, Change::Set { field: other_field, .. }) => field == other_field,
            _ => false,
        };
        if !is_same {
            return false;
        }
    }
    true
}

/// True if the library will accept both of these edits or reject both, as long as no other
/// edit to the page comes in between. Then saving only the newer one is as good as saving
/// both. Damage in the file is the exception, because it can stop only one of them. Then the
/// newer one is handed back.
///
/// Without this, a broken edit could take a good one's place, or a good one could hide that
/// an older one was broken. Checking a long stroke is slow, so never call this while holding
/// the queue.
fn has_same_fate(older: &Edit, newer: &Edit) -> bool {
    // A bug that panics here must not lose the edit or end autosave.
    let check =
        || changes_the_same(older, newer) && older.is_sound() && newer.is_sound() && settings_match(older, newer);
    catch_unwind(AssertUnwindSafe(check)).unwrap_or(false)
}

/// The part of `has_same_fate` that `Edit::is_sound` doesn't cover. Both edits must change
/// the same things.
fn settings_match(older: &Edit, newer: &Edit) -> bool {
    let mut entries = HashSet::new();
    let mut fields = HashSet::new();
    for (one, other) in older.changes.iter().zip(&newer.changes) {
        let is_first = match one {
            Change::Replace { list, entry } => entries.insert((*list, entry.id())),
            Change::Set { field, .. } => fields.insert(field),
            _ => false,
        };
        // A group that changes one thing twice is rare, so it just waits.
        if !is_first {
            return false;
        }
        if let (Change::Set { field, json }, Change::Set { json: other_json, .. }) = (one, other) {
            match (needs(field, json.as_deref()), needs(field, other_json.as_deref())) {
                (Ok(one), Ok(other)) if one == other => {}
                _ => return false,
            }
        }
    }
    true
}

/// Checks a setting as the store will, without looking at the page. Gives back the parts of
/// it that decide whether the size and the paper go together, which is `page::check_fit`.
/// Any other setting has no such parts.
fn needs(field: &str, json: Option<&str>) -> Result<Vec<Option<String>>> {
    let Some(json) = check_setting(field, json)? else {
        return Ok(vec![]);
    };
    if field == "size" {
        if json == "null" {
            return Ok(vec![None]);
        }
        return Ok(vec![page::fields(&json)?.remove("width")]);
    }
    if field == "paper" {
        let mut paper = page::fields(&json)?;
        let kind = paper.remove("kind");
        // Paper of a kind this version doesn't know may have any sort of margin.
        return Ok(vec![kind, paper.remove("margin").map(|margin| margin_x(&margin))]);
    }
    Ok(vec![])
}

/// Where the margin line is. If it has no such place, the whole margin has to match.
fn margin_x(margin: &str) -> String {
    match page::fields(margin) {
        Ok(mut fields) => fields.remove("x").unwrap_or(margin.to_owned()),
        Err(_) => margin.to_owned(),
    }
}

impl Library {
    /// Opens the library in this folder, or starts an empty one.
    pub fn open(folder: impl AsRef<Path>) -> Result<Library> {
        let shared = Arc::new(Shared {
            store: Mutex::new(Store::open(folder.as_ref())?),
            queue: Mutex::default(),
            news: Condvar::new(),
        });
        let theirs = shared.clone();
        let saver = std::thread::Builder::new().name("nibla-autosave".into()).spawn(move || theirs.keep_saving())?;
        Ok(Library { shared, files: Files::open(folder.as_ref()), saver: Some(saver) })
    }

    pub(crate) fn store(&self) -> MutexGuard<'_, Store> {
        self.shared.store()
    }

    /// Reads a page, including any changes still waiting to be saved.
    ///
    /// It first waits for those changes to be saved. If the device can't, it shows the
    /// page with them anyway, and [`Page::has_unsaved_changes`] says so. A group of changes
    /// that will be rejected isn't shown, not even in part. Once the device can save, all
    /// of it comes back through [`Library::take_rejected`].
    ///
    /// A page with damage opens with everything that can be read. See [`Page::damage`].
    pub fn page(&self, id: Uuid) -> Result<Page> {
        // This counts edits the store has just dealt with too. So when this returns, those
        // that were rejected can already be found with `take_rejected`.
        let is_waiting = self.shared.queue().waiting.iter().any(|edit| edit.page == id);
        if is_waiting {
            // An error here only means that something is still waiting. `read` adds what
            // is waiting for this page, and `trouble` keeps the reason.
            let _ = self.save();
        }
        self.shared.read(id)
    }

    /// Changes a page. Returns at once, before anything is saved.
    ///
    /// If a call only replaces entries and sets fields, it takes the place of an older call
    /// that did so for exactly the same ones, in the same order. That only works if the
    /// older one is the newest change waiting for the page. So rewriting strokes on a full
    /// device doesn't fill up the memory. Everything else waits one by one.
    ///
    /// Changes that must be saved together belong in one call.
    pub fn change(&self, page: Uuid, changes: Vec<Change>) {
        let edit = Edit::new(page, changes);
        let older = self.shared.queue().older_copy_of(&edit);
        let mut same_fate_as = None;
        if let Some(older) = older {
            // Only done when it's needed, and never while holding the queue. The edits
            // remember which strokes are fine.
            if has_same_fate(&older, &edit) {
                same_fate_as = Some(older.number);
            }
        }
        self.shared.queue().add(edit, same_fate_as);
        self.shared.news.notify_all();
    }

    /// Waits until every change so far is on the disk. Call this when the app
    /// goes to the background. After an error, the changes are kept and tried again.
    ///
    /// Rejected changes count as dealt with, so check [`Library::take_rejected`] too.
    pub fn save(&self) -> Result<()> {
        let mut queue = self.shared.queue();
        let (target, failures) = (queue.sent, queue.failures);
        queue.hurry = true;
        self.shared.news.notify_all();
        while queue.waiting.front().is_some_and(|edit| edit.number <= target) {
            // An attempt that began before the newest change says nothing about that change.
            let failed = queue.failures > failures && queue.failed_through >= target;
            if let Some(error) = queue.trouble.clone().filter(|_| failed) {
                return Err(error);
            }
            queue = self.shared.wait(queue);
        }
        Ok(())
    }

    /// Why changes aren't being saved right now, if they aren't. The app should show this.
    pub fn trouble(&self) -> Option<Error> {
        self.shared.queue().trouble.clone()
    }

    /// Hands over the changes that couldn't be made since the last call. If the same entries
    /// and fields were changed several times while waiting, only the newest may be here.
    pub fn take_rejected(&self) -> Vec<Rejected> {
        std::mem::take(&mut self.shared.queue().rejected)
    }
}

/// Saves what is waiting. Call [`Library::save`] first to learn whether it worked.
impl Drop for Library {
    fn drop(&mut self) {
        self.shared.queue().closing = true;
        self.shared.news.notify_all();
        if let Some(saver) = self.saver.take() {
            let _ = saver.join();
        }
    }
}

impl Shared {
    // A lock is only poisoned if a thread panicked while holding it. The database
    // undoes half-done work by itself, so carrying on is safe and keeps ink flowing.
    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait<'a>(&self, queue: MutexGuard<'a, Queue>) -> MutexGuard<'a, Queue> {
        self.news.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The page as it is on the disk, with the edits that are still waiting made to it.
    fn read(&self, id: Uuid) -> Result<Page> {
        let mut store = self.store();
        // Nothing can be saved while the store is held, so the page and the edits found
        // here belong together. The queue is only held to copy the list, because the pen
        // needs it. Whoever needs both must take the store first, or they could deadlock.
        let queue = self.queue();
        let unsaved = queue.unsaved(id);
        let is_refusing = queue.is_refusing(id);
        drop(queue);
        let mut page = store.page(id)?;
        drop(store);
        page.unsaved = is_refusing || !unsaved.is_empty();
        // Nothing can be saved to a damaged page, so what is waiting will be handed back.
        if unsaved.is_empty() || page.damage.is_some() {
            return Ok(page);
        }
        // A bug that panics here must not take the app down.
        let preview = catch_unwind(AssertUnwindSafe(|| Store::preview(&page, &unsaved)));
        preview.unwrap_or_else(|_| Err(Error::Storage("showing unsaved changes crashed".into())))
    }

    fn keep_saving(&self) {
        loop {
            let mut queue = self.queue();
            while queue.waiting.is_empty() && !queue.closing {
                queue = self.wait(queue);
            }
            if queue.waiting.is_empty() {
                return;
            }
            queue.hurry = false;
            let tried = queue.sent;
            let batch = queue.start_batch();
            drop(queue);

            let mut outcome = self.save_batch(&batch);
            // It may hold old copies of ink, so don't keep it during the pause below.
            drop(batch);
            if outcome.trouble.is_some() {
                outcome.same_fate = self.check_copies();
            }

            let mut queue = self.queue();
            queue.end_batch(outcome, tried);
            self.news.notify_all();
            if queue.trouble.is_some() {
                if queue.closing && queue.sent == tried {
                    return;
                }
                let _ = self.news.wait_timeout_while(queue, RETRY, |q| !q.hurry && !q.closing);
            }
        }
    }

    /// Finds out which waiting copies may merge, without holding the queue meanwhile.
    fn check_copies(&self) -> HashSet<(u64, u64)> {
        let unchecked = self.queue().unchecked_copies();
        find_same_fate(&unchecked)
    }

    /// Saves everything in one go if it can. If that fails, saves what it can one by
    /// one, so that a single damaged page can't stop the others from being saved.
    fn save_batch(&self, batch: &[Arc<Edit>]) -> Outcome {
        let mut outcome = Outcome::default();
        match self.try_to_save(batch, &mut outcome) {
            Ok(()) => return outcome,
            // Every page would wait for the same lock, one after the other.
            Err(Error::Busy) => {
                outcome.trouble = Some(Error::Busy);
                return outcome;
            }
            Err(_) => {}
        }
        let mut stuck = HashSet::new();
        let mut failed_in_a_row = 0;
        for edit in batch {
            // Later edits to a stuck page must wait, or they'd be saved out of order.
            if stuck.contains(&edit.page) {
                continue;
            }
            match self.try_to_save(std::slice::from_ref(edit), &mut outcome) {
                Ok(()) => failed_in_a_row = 0,
                Err(error) => {
                    outcome.trouble = Some(error);
                    stuck.insert(edit.page);
                    failed_in_a_row += 1;
                    if failed_in_a_row == GIVE_UP {
                        break;
                    }
                }
            }
        }
        outcome
    }

    fn try_to_save(&self, edits: &[Arc<Edit>], outcome: &mut Outcome) -> Result<()> {
        // A bug that panics here must not end autosave for good.
        let mut store = self.store();
        let saved = catch_unwind(AssertUnwindSafe(|| store.apply(edits.iter().map(|edit| &**edit))));
        let rejected = saved.unwrap_or_else(|_| Err(Error::Storage("saving crashed".into())))?;
        // Noted before the store is let go, so that no reader can see these edits both on
        // the disk and in the queue.
        let mut queue = self.queue();
        queue.settled.extend(edits.iter().map(|edit| edit.number));
        queue.refused.extend(rejected.iter().map(|(i, _)| edits[*i].number));
        drop(queue);
        drop(store);
        for (i, why) in rejected {
            let Edit { page, changes, .. } = &*edits[i];
            outcome.rejected.push(Rejected { page: *page, changes: changes.clone(), why });
        }
        outcome.finished.extend(edits.iter().map(|edit| edit.number));
        Ok(())
    }
}

#[derive(Default)]
struct Outcome {
    /// Numbers of the edits that were saved or rejected.
    finished: HashSet<u64>,
    rejected: Vec<Rejected>,
    trouble: Option<Error>,
    /// Numbers of the waiting pairs that may merge after a failed try, the older one first.
    same_fate: HashSet<(u64, u64)>,
}

fn find_same_fate(pairs: &[(Arc<Edit>, Arc<Edit>)]) -> HashSet<(u64, u64)> {
    let mut same_fate = HashSet::new();
    for (older, newer) in pairs {
        if has_same_fate(older, newer) {
            same_fate.insert((older.number, newer.number));
        }
    }
    same_fate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entry, List, Place};

    const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

    fn library_with_page() -> (tempfile::TempDir, Library, Uuid) {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
        (folder, library, page.id())
    }

    /// Text that doesn't compress, so a few entries are sure to need more room.
    fn write_some(library: &Library, page: Uuid) {
        let noise: String = (0..500).map(|_| Uuid::new_v4().to_string()).collect();
        let entry = Entry::parse(&format!(r#"{{"id":"{}","noise":"{noise}"}}"#, Uuid::new_v4())).unwrap();
        library.change(page, vec![Change::Add { list: List::Items, entry, place: Place::End }]);
    }

    fn count(library: &Library, page: Uuid) -> usize {
        library.page(page).unwrap().list(List::Items).len()
    }

    #[test]
    fn a_full_device_loses_nothing_and_recovers_by_itself() {
        let (folder, library, page) = library_with_page();
        let other = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&other)).unwrap();
        write_some(&library, page);
        library.save().unwrap();

        library.shared.store().set_full(true);
        for _ in 0..5 {
            write_some(&library, page);
        }
        let started = std::time::Instant::now();
        assert_eq!(library.save(), Err(Error::Full));
        assert_eq!(library.save(), Err(Error::Full));
        assert!(started.elapsed() < RETRY / 2, "save must not wait for the next retry");
        assert_eq!(library.trouble(), Some(Error::Full));
        let failures = library.shared.queue().failures;
        std::thread::sleep(RETRY / 2);
        assert!(library.shared.queue().failures <= failures + 1, "it must pause between tries");
        // This used to expect an error, because the page would have opened with ink missing.
        let shown = library.page(page).unwrap();
        assert_eq!(shown.list(List::Items).len(), 6, "it must not show a page with ink missing");
        assert!(shown.has_unsaved_changes());
        library.page(other.id()).expect("other pages still open");

        library.shared.store().set_full(false);
        let started = std::time::Instant::now();
        while library.trouble().is_some() {
            assert!(started.elapsed() < RETRY * 5, "it never tried again");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(count(&library, page), 6);
        assert!(library.take_rejected().is_empty());
        drop(library);
        assert_eq!(count(&Library::open(folder.path()).unwrap(), page), 6);
    }

    #[test]
    fn closing_saves_what_is_waiting() {
        let (folder, library, page) = library_with_page();
        for _ in 0..20 {
            write_some(&library, page);
        }
        drop(library);
        assert_eq!(count(&Library::open(folder.path()).unwrap(), page), 20);
    }

    #[test]
    fn closing_a_full_device_does_not_hang() {
        let (_folder, library, page) = library_with_page();
        library.shared.store().set_full(true);
        write_some(&library, page);
        drop(library);
    }

    #[test]
    fn writing_never_waits_for_the_disk() {
        let (_folder, library, page) = library_with_page();
        let busy = library.shared.store();
        let started = std::time::Instant::now();
        for _ in 0..50 {
            write_some(&library, page);
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        drop(busy);
        assert_eq!(count(&library, page), 50);
    }

    #[test]
    fn other_databases_and_newer_libraries_are_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("library.sqlite");
        let other = rusqlite::Connection::open(&file).unwrap();
        other.execute_batch("CREATE TABLE recipes (name TEXT)").unwrap();
        assert!(matches!(Library::open(folder.path()), Err(Error::NotALibrary)));
        drop(other);
        std::fs::remove_file(&file).unwrap();

        drop(Library::open(folder.path()).unwrap());
        rusqlite::Connection::open(&file).unwrap().pragma_update(None, "user_version", 99).unwrap();
        let before = std::fs::read(&file).unwrap();
        assert!(matches!(Library::open(folder.path()), Err(Error::NewerLibrary)));
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
    /// Makes every save to one page fail, as a device that can't write there would. Real
    /// damage wouldn't do, because then the edits are handed back at once.
    fn refuse(library: &Library, page: Uuid) {
        library.shared.store().stuck.insert(page);
    }

    #[test]
    fn one_stuck_page_does_not_stop_the_others() {
        let (folder, library, bad) = library_with_page();
        let good = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&good)).unwrap();
        refuse(&library, bad);
        library.change(bad, vec![Change::Set { field: "bookmark".into(), json: None }]);
        write_some(&library, bad);
        write_some(&library, good.id());
        assert!(library.save().is_err());
        assert!(library.trouble().is_some());
        assert_eq!(library.shared.queue().waiting.len(), 2, "both edits to the bad page wait, in order");
        write_some(&library, good.id());
        assert_eq!(count(&library, good.id()), 2, "a good page still opens");
        drop(library);
        assert_eq!(count(&Library::open(folder.path()).unwrap(), good.id()), 2);
    }

    #[test]
    fn ink_sent_during_a_failing_save_is_still_tried_when_closing() {
        let (folder, library, bad) = library_with_page();
        let good = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&good)).unwrap();
        refuse(&library, bad);
        // Holding the store stops the saver after it has taken its batch.
        let store = library.shared.store();
        library.change(bad, vec![Change::Set { field: "bookmark".into(), json: None }]);
        wait_until_taken(&library);
        write_some(&library, good.id());
        library.shared.queue().closing = true;
        drop(store);
        drop(library);
        assert_eq!(count(&Library::open(folder.path()).unwrap(), good.id()), 1);
    }

    #[test]
    fn save_tries_the_newest_ink_before_giving_an_error() {
        let (_folder, library, bad) = library_with_page();
        let good = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&good)).unwrap();
        refuse(&library, bad);
        let store = library.shared.store();
        library.change(bad, vec![Change::Set { field: "bookmark".into(), json: None }]);
        wait_until_taken(&library);
        write_some(&library, good.id());
        std::thread::scope(|scope| {
            let saving = scope.spawn(|| library.save());
            std::thread::sleep(Duration::from_millis(100));
            drop(store);
            assert!(saving.join().unwrap().is_err());
        });
        assert!(library.shared.queue().waiting.iter().all(|edit| edit.page == bad));
    }

    #[test]
    fn many_stuck_pages_do_not_stop_a_good_one() {
        let (_folder, library, good) = library_with_page();
        let bad: Vec<Page> = (0..GIVE_UP + 5).map(|_| Page::blank("null", PAPER).unwrap()).collect();
        for page in &bad {
            library.new_notebook("Test", None, None, std::slice::from_ref(page)).unwrap();
            refuse(&library, page.id());
        }
        let store = library.shared.store();
        for page in &bad {
            library.change(page.id(), vec![Change::Set { field: "bookmark".into(), json: None }]);
            write_some(&library, good);
        }
        drop(store);
        assert!(library.save().is_err());
        assert_eq!(count(&library, good), bad.len());
    }

    #[test]
    fn a_locked_library_is_not_waited_for_once_per_page() {
        let (folder, library, _) = library_with_page();
        let pages: Vec<Page> = (0..10).map(|_| Page::blank("null", PAPER).unwrap()).collect();
        for page in &pages {
            library.new_notebook("Test", None, None, std::slice::from_ref(page)).unwrap();
        }
        let lock = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        for page in &pages {
            write_some(&library, page.id());
        }
        let started = std::time::Instant::now();
        assert_eq!(library.save(), Err(Error::Busy));
        assert!(started.elapsed() < Duration::from_secs(6), "ten waits would last 10 seconds");
        drop(lock);
        library.save().unwrap();
    }

    #[test]
    fn a_crash_while_saving_does_not_end_autosave() {
        let (_folder, library, page) = library_with_page();
        library.shared.store().panic_next = true;
        write_some(&library, page);
        library.shared.store().panic_next = true;
        write_some(&library, page);
        let _ = library.save();
        library.save().unwrap();
        assert_eq!(library.trouble(), None);
        assert_eq!(count(&library, page), 2);
    }

    /// An image, because it needs no points. `version` tells one copy from the next.
    fn image(id: Uuid, version: usize) -> Entry {
        Entry::parse(&format!(r#"{{"kind":"image","id":"{id}","version":{version}}}"#)).unwrap()
    }

    fn put(entry: Entry) -> Change {
        Change::Add { list: List::Items, entry, place: Place::End }
    }

    fn replace(entry: Entry) -> Change {
        Change::Replace { list: List::Items, entry }
    }

    /// Waits until the saver has taken every edit so far. Hold the store while calling this,
    /// so that the saver then stops before it writes them.
    fn wait_until_taken(library: &Library) {
        let started = std::time::Instant::now();
        loop {
            let queue = library.shared.queue();
            if queue.saving_through == queue.sent {
                return;
            }
            drop(queue);
            assert!(started.elapsed() < Duration::from_secs(20), "the saver never started");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Adds an edit straight to a queue, checked as `Library::change` would.
    fn send(queue: &mut Queue, page: Uuid, changes: Vec<Change>) {
        let edit = Edit::new(page, changes);
        let mut same_fate_as = None;
        if let Some(older) = queue.older_copy_of(&edit)
            && has_same_fate(&older, &edit)
        {
            same_fate_as = Some(older.number);
        }
        queue.add(edit, same_fate_as);
    }

    /// What the saver does after a try: check first, then end the batch.
    fn finish(queue: &mut Queue, mut outcome: Outcome, tried: u64) {
        outcome.same_fate = find_same_fate(&queue.unchecked_copies());
        queue.end_batch(outcome, tried);
    }

    /// The changes that are waiting, one edit after the other.
    fn waiting(library: &Library) -> Vec<Vec<Change>> {
        library.shared.queue().waiting.iter().map(|edit| edit.changes.clone()).collect()
    }

    #[test]
    fn rewriting_a_stroke_on_a_full_device_keeps_one_waiting_copy() {
        let (_folder, library, page) = library_with_page();
        let other = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&other)).unwrap();
        // A stroke on each of two pages. Two on one page would each have to wait their turn.
        let strokes = [(page, Uuid::new_v4()), (other.id(), Uuid::new_v4())];
        for (page, id) in strokes {
            library.change(page, vec![put(image(id, 0))]);
        }
        library.save().unwrap();

        library.shared.store().set_full(true);
        write_some(&library, page);
        write_some(&library, other.id());
        assert_eq!(library.save(), Err(Error::Full));
        let mut most = 0;
        for version in 1..=10_000 {
            for (page, id) in strokes {
                library.change(page, vec![replace(image(id, version))]);
            }
            most = most.max(library.shared.queue().waiting.len());
            if version % 1000 == 0 {
                assert_eq!(library.save(), Err(Error::Full), "it keeps trying");
            }
        }
        // While one copy is being tried, a newer one has to wait beside it.
        assert!(most <= 2 + 2 * strokes.len(), "{most} edits were waiting at once");
        assert_eq!(library.save(), Err(Error::Full));
        assert_eq!(library.shared.queue().waiting.len(), 2 + strokes.len());

        library.shared.store().set_full(false);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        let saved = library.page(page).unwrap();
        assert_eq!(saved.list(List::Items)[0], image(strokes[0].1, 10_000));
        assert_eq!(saved.list(List::Items).len(), 2);
        assert_eq!(library.page(other.id()).unwrap().list(List::Items)[0], image(strokes[1].1, 10_000));
    }

    /// Ink moves from one stroke to another in separate edits, and only the small one fits
    /// on the device. If it were saved first, killing the app now would lose the ink.
    #[test]
    fn a_stroke_that_gives_ink_away_never_overtakes_the_one_that_gets_it() {
        let (folder, library, page) = library_with_page();
        let (giver, getter) = (Uuid::new_v4(), Uuid::new_v4());
        let with_ink = |id: Uuid, version: usize| {
            let mut noise = String::new();
            for _ in 0..2000 {
                noise.push_str(&Uuid::new_v4().to_string());
            }
            image(id, version).with("ink", &format!("\"{noise}\"")).unwrap()
        };
        let old = with_ink(giver, 0);
        library.change(page, vec![put(old.clone())]);
        library.change(page, vec![put(image(getter, 0))]);
        library.save().unwrap();

        library.shared.store().set_full(true);
        let sent = [
            vec![replace(with_ink(giver, 1).with("more", old.json()).unwrap())],
            vec![replace(with_ink(getter, 1).with("more", old.json()).unwrap())],
            vec![replace(image(giver, 2))],
        ];
        for changes in &sent {
            library.change(page, changes.clone());
            assert_eq!(library.save(), Err(Error::Full));
        }
        let on_disk = Store::open(folder.path()).unwrap().page(page).unwrap();
        assert_eq!(on_disk.list(List::Items), [old, image(getter, 0)], "the ink must still be on the disk");
        assert_eq!(waiting(&library), sent);
    }

    #[test]
    fn a_change_sent_while_the_older_one_is_being_saved_is_not_lost() {
        let (_folder, library, page) = library_with_page();
        let id = Uuid::new_v4();
        library.change(page, vec![put(image(id, 0))]);
        library.save().unwrap();
        // Holding the store stops the saver after it has taken its batch.
        let store = library.shared.store();
        library.change(page, vec![replace(image(id, 1))]);
        wait_until_taken(&library);
        library.change(page, vec![replace(image(id, 2))]);
        library.change(page, vec![replace(image(id, 3))]);
        assert_eq!(waiting(&library), [[replace(image(id, 1))], [replace(image(id, 3))]]);
        drop(store);
        assert_eq!(library.page(page).unwrap().list(List::Items), [image(id, 3)]);
    }

    #[test]
    fn copies_do_not_pile_up_when_ink_arrives_during_every_failed_try() {
        let (page, id) = (Uuid::new_v4(), Uuid::new_v4());
        let mut queue = Queue::default();
        for try_number in 0..50 {
            send(&mut queue, page, vec![replace(image(id, try_number * 2))]);
            let tried = queue.sent;
            assert_eq!(queue.start_batch().len(), 1);
            send(&mut queue, page, vec![replace(image(id, try_number * 2 + 1))]);
            assert_eq!(queue.waiting.len(), 2, "the copy being written is left alone");
            finish(&mut queue, Outcome { trouble: Some(Error::Full), ..Outcome::default() }, tried);
            assert_eq!(queue.waiting.len(), 1);
            assert_eq!(queue.waiting[0].changes, [replace(image(id, try_number * 2 + 1))]);
        }
    }

    #[test]
    fn the_saver_merges_a_copy_that_arrived_during_a_failed_try() {
        let (_folder, library, page) = library_with_page();
        let id = Uuid::new_v4();
        library.change(page, vec![put(image(id, 0))]);
        library.save().unwrap();
        let big = |version: usize| {
            let mut noise = String::new();
            for _ in 0..2000 {
                noise.push_str(&Uuid::new_v4().to_string());
            }
            replace(image(id, version).with("noise", &format!("\"{noise}\"")).unwrap())
        };
        let newest = big(2);
        let store = library.shared.store();
        store.set_full(true);
        library.change(page, vec![big(1)]);
        wait_until_taken(&library);
        library.change(page, vec![newest.clone()]);
        assert_eq!(library.shared.queue().waiting.len(), 2);
        drop(store);
        assert_eq!(library.save(), Err(Error::Full));
        assert_eq!(waiting(&library), [[newest]]);
    }

    #[test]
    fn a_good_stroke_never_hides_that_an_older_one_was_broken() {
        let (page, stroke) = (Uuid::new_v4(), format!(r#""kind":"stroke","id":"{}""#, Uuid::new_v4()));
        let good = format!(
            r##"{{{stroke},"tool":"pen","color":"#1a1a1aff","width":1,"dash":"solid","start":1,"points":{{"x":[1],"y":[1],"t":[0]}}}}"##
        );
        let broken = vec![replace(Entry::parse(&format!("{{{stroke}}}")).unwrap())];
        let good = vec![replace(Entry::parse(&good).unwrap())];
        assert!(Edit::new(page, good.clone()).is_sound());
        let mut queue = Queue::default();
        send(&mut queue, page, broken);
        send(&mut queue, page, good);
        assert_eq!(queue.waiting.len(), 2);
        let tried = queue.sent;
        queue.start_batch();
        finish(&mut queue, Outcome { trouble: Some(Error::Full), ..Outcome::default() }, tried);
        assert_eq!(queue.waiting.len(), 2, "the broken one still has to be reported");
    }

    #[test]
    fn a_replace_never_jumps_over_another_change_to_its_page() {
        let [id, new] = [Uuid::new_v4(), Uuid::new_v4()];
        let remove = |id| Change::Remove { list: List::Items, id };
        let bookmark = Change::Set { field: "bookmark".into(), json: None };
        let line = Change::Replace { list: List::Lines, entry: image(id, 1) };
        let typed = replace(Entry::parse(&format!(r#"{{"kind":"line","line":"{id}"}}"#)).unwrap());
        let broken = replace(Entry::parse(&format!(r#"{{"kind":"stroke","id":"{id}"}}"#)).unwrap());
        for between in [
            None,
            Some(vec![bookmark]),
            Some(vec![replace(image(new, 1))]),
            Some(vec![put(image(new, 1))]),
            Some(vec![remove(new)]),
            Some(vec![remove(id)]),
            Some(vec![put(image(id, 1))]),
            Some(vec![replace(image(id, 1)), remove(new)]),
            Some(vec![line]),
            Some(vec![typed]),
            Some(vec![broken]),
        ] {
            let mut queue = Queue::default();
            let page = Uuid::new_v4();
            let other_page = Uuid::new_v4();
            let (first, last) = (vec![replace(image(id, 0))], vec![replace(image(id, 2))]);
            let other = vec![put(image(id, 7))]; // Another page never matters.
            send(&mut queue, page, first.clone());
            if let Some(between) = &between {
                send(&mut queue, page, between.clone());
            }
            send(&mut queue, other_page, other.clone());
            send(&mut queue, page, last.clone());
            let expected = match between {
                None => vec![last, other],
                Some(between) => vec![first, between, other, last],
            };
            let left: Vec<Vec<Change>> = queue.waiting.iter().map(|edit| edit.changes.clone()).collect();
            assert_eq!(left, expected);
            // A failed save doesn't change that.
            let tried = queue.sent;
            queue.start_batch();
            finish(&mut queue, Outcome { trouble: Some(Error::Full), ..Outcome::default() }, tried);
            let left: Vec<Vec<Change>> = queue.waiting.iter().map(|edit| edit.changes.clone()).collect();
            assert_eq!(left, expected);
        }
    }

    #[test]
    fn add_then_replace_then_remove_ends_with_nothing() {
        let (_folder, library, page) = library_with_page();
        let id = Uuid::new_v4();
        let store = library.shared.store();
        library.change(page, vec![put(image(id, 0))]);
        library.change(page, vec![replace(image(id, 1))]);
        library.change(page, vec![replace(image(id, 2))]);
        library.change(page, vec![Change::Remove { list: List::Items, id }]);
        library.change(page, vec![replace(image(id, 3))]);
        drop(store);
        assert_eq!(count(&library, page), 0);
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].changes, [replace(image(id, 3))]);
        assert_eq!(rejected[0].why, Error::NoSuchEntry(id));
    }

    #[test]
    fn a_broken_stroke_never_takes_the_place_of_a_good_one() {
        let (_folder, library, page) = library_with_page();
        let id = Uuid::new_v4();
        let points = r#"{"x":[1],"y":[1],"t":[0]}"#;
        let good = |width: usize| {
            let json = format!(
                r##"{{"kind":"stroke","id":"{id}","tool":"pen","color":"#1a1a1aff","width":{width},"dash":"solid","start":1,"points":{points}}}"##
            );
            Entry::parse(&json).unwrap()
        };
        library.change(page, vec![put(good(1))]);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        let store = library.shared.store();
        library.change(page, vec![Change::Set { field: "bookmark".into(), json: None }]);
        wait_until_taken(&library);
        for width in [2, 3, 0, 0] {
            library.change(page, vec![replace(good(width))]);
        }
        assert_eq!(library.shared.queue().waiting.len(), 4, "only the two good ones merge");
        drop(store);
        assert_eq!(library.page(page).unwrap().list(List::Items), [good(3)]);
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 2);
        assert!(rejected.iter().all(|rejected| rejected.changes == [replace(good(0))]));
    }

    /// Sends the same random edits to two libraries: one saves each edit by itself, the
    /// other lets them wait and merge, with saves that work, fail or stop halfway.
    #[test]
    fn merging_random_edits_changes_nothing_you_can_see() {
        let mut seed: u64 = 11;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        let (mut merged, mut rejections, mut sent) = (0, 0, 0);
        for _ in 0..60 {
            let (_plain_folder, plain, first) = library_with_page();
            let (_folder, library, _) = library_with_page();
            let pages =
                [Page::parse(&plain.page(first).unwrap().to_json()).unwrap(), Page::blank("null", PAPER).unwrap()];
            plain.new_notebook("Two", None, None, &pages[1..]).unwrap();
            library.new_notebook("Two", None, None, &pages).unwrap();
            let ids = [(); 3].map(|_| Uuid::new_v4());
            let mut expected: Vec<Rejected> = vec![];
            let mut queue = Queue::default();

            // Half the time, the same entry or page as last time, as with a live stroke.
            let (mut id, mut page) = (ids[0], pages[0].id());

            for version in 0..60 {
                let mut changes = vec![];
                let size = if random(6) == 0 { 2 } else { 1 };
                for _ in 0..size {
                    if random(2) == 0 {
                        id = ids[random(ids.len())];
                    }
                    let list = if random(4) == 0 { List::Lines } else { List::Items };
                    let entry = match random(8) {
                        0 => Entry::parse(&format!(r#"{{"kind":"stroke","id":"{id}","version":{version}}}"#)).unwrap(),
                        1..=2 => {
                            Entry::parse(&format!(r#"{{"kind":"line","line":"{id}","version":{version}}}"#)).unwrap()
                        }
                        _ => image(id, version),
                    };
                    changes.push(match random(10) {
                        0..=1 => Change::Add { list, entry, place: Place::Start },
                        2 => Change::Remove { list, id },
                        3 => Change::Set { field: "bookmark".into(), json: Some(version.to_string()) },
                        _ => Change::Replace { list, entry },
                    });
                }
                if random(2) == 0 {
                    page = pages[random(2)].id();
                }
                sent += 1;
                let before = queue.waiting.len();
                send(&mut queue, page, changes.clone());
                if queue.waiting.len() == before {
                    merged += 1;
                }
                let edit = Edit::new(page, changes.clone());
                if let Some((_, why)) = plain.shared.store().apply(std::iter::once(&edit)).unwrap().pop() {
                    expected.push(Rejected { page, changes, why });
                }

                // A save begins, more edits arrive, and then it ends in one of three ways.
                if random(8) == 0 {
                    let tried = queue.sent;
                    let batch = queue.start_batch();
                    for later in 0..random(3) {
                        let entry = image(ids[0], 1000 + version * 10 + later);
                        let changes = vec![replace(entry)];
                        send(&mut queue, page, changes.clone());
                        let edit = Edit::new(page, changes.clone());
                        if let Some((_, why)) = plain.shared.store().apply(std::iter::once(&edit)).unwrap().pop() {
                            expected.push(Rejected { page, changes, why });
                        }
                    }
                    let mut outcome = Outcome::default();
                    match random(3) {
                        0 => outcome.trouble = Some(Error::Full),
                        1 => {
                            // Only one page could be saved.
                            let saved: Vec<Arc<Edit>> =
                                batch.iter().filter(|edit| edit.page == page).cloned().collect();
                            library.shared.try_to_save(&saved, &mut outcome).unwrap();
                            outcome.trouble = Some(Error::Full);
                        }
                        _ => library.shared.try_to_save(&batch, &mut outcome).unwrap(),
                    }
                    drop(batch);
                    finish(&mut queue, outcome, tried);
                }
            }
            let tried = queue.sent;
            let batch = queue.start_batch();
            let mut outcome = Outcome::default();
            library.shared.try_to_save(&batch, &mut outcome).unwrap();
            queue.end_batch(outcome, tried);
            assert!(queue.waiting.is_empty());

            for page in &pages {
                let (one, other) = (plain.page(page.id()).unwrap(), library.page(page.id()).unwrap());
                for list in List::ALL {
                    assert_eq!(one.list(list), other.list(list));
                }
                assert_eq!(one.field("bookmark"), other.field("bookmark"));
            }
            // Nothing is reported that shouldn't be. What is missing was replaced by a
            // newer copy of the same entry, and that one is reported.
            let same = |a: &Rejected, b: &Rejected| a.page == b.page && a.changes == b.changes && a.why == b.why;
            for rejected in &queue.rejected {
                assert!(expected.iter().any(|other| same(other, rejected)), "{rejected:?} was fine");
            }
            for (i, rejected) in expected.iter().enumerate() {
                if queue.rejected.iter().any(|other| same(other, rejected)) {
                    continue;
                }
                let edit = Edit::new(rejected.page, rejected.changes.clone());
                let is_one_replace = matches!(edit.changes.as_slice(), [Change::Replace { .. }]);
                assert!(is_one_replace && edit.is_sound(), "{rejected:?} was never reported");
                let newer = expected[i + 1..].iter().any(|newer| {
                    newer.page == rejected.page
                        && changes_the_same(&edit, &Edit::new(newer.page, newer.changes.clone()))
                        && queue.rejected.iter().any(|other| same(other, newer))
                });
                assert!(newer, "{rejected:?} was never reported");
            }
            rejections += expected.len();
        }
        assert!(merged > 100, "only {merged} of {sent} edits merged, so this proved little");
        assert!(rejections > 100, "only {rejections} edits were rejected, so this proved little");
    }

    fn set(field: &str, json: impl Into<String>) -> Change {
        Change::Set { field: field.into(), json: Some(json.into()) }
    }

    /// Plain paper. With a margin line, it only fits a page that is wide enough.
    fn paper(color: usize, margin: Option<usize>) -> String {
        let margin = match margin {
            Some(x) => format!(r##","margin":{{"x":{x},"color":"#ff0000ff"}}"##),
            None => String::new(),
        };
        format!(r##"{{"kind":"plain","color":"#{color:06x}ff","pattern":"blank"{margin}}}"##)
    }

    /// Sends 10,000 edits made by `make` to a full device, and checks that only the newest
    /// one is kept. Gives back the page once there is room again.
    fn rewrite_while_full(strokes: &[Uuid], first: Vec<Change>, make: impl Fn(usize) -> Vec<Change>) -> Page {
        let (_folder, library, page) = library_with_page();
        for id in strokes {
            library.change(page, vec![put(image(*id, 0))]);
        }
        library.save().unwrap();
        library.shared.store().set_full(true);
        write_some(&library, page);
        library.change(page, first.clone());
        assert_eq!(library.save(), Err(Error::Full));
        let mut most = 0;
        for version in 1..=10_000 {
            library.change(page, make(version));
            most = most.max(library.shared.queue().waiting.len());
            if version % 1000 == 0 {
                assert_eq!(library.save(), Err(Error::Full), "it keeps trying");
            }
        }
        // The ink that doesn't fit, `first`, one copy being tried and a newer one beside it.
        assert!(most <= 4, "{most} edits were waiting at once");
        assert_eq!(library.save(), Err(Error::Full));
        assert_eq!(waiting(&library)[1..], [first, make(10_000)]);
        library.shared.store().set_full(false);
        library.save().unwrap();
        assert!(library.take_rejected().is_empty());
        library.page(page).unwrap()
    }

    #[test]
    fn repeated_sets_on_a_full_device_keep_one_waiting_copy() {
        let start = vec![put(image(Uuid::new_v4(), 0))];
        let saved = rewrite_while_full(&[], start.clone(), |version| vec![set("bookmark", version.to_string())]);
        assert_eq!(saved.field("bookmark"), Some("10000"));
        let saved = rewrite_while_full(&[], start.clone(), |version| vec![set("paper", paper(version, None))]);
        assert_eq!(saved.field("paper"), Some(paper(10_000, None).as_str()));
        // Two fields in one call.
        let saved = rewrite_while_full(&[], start, |version| {
            vec![set("bookmark", version.to_string()), set("newer", (version + 1).to_string())]
        });
        assert_eq!((saved.field("bookmark"), saved.field("newer")), (Some("10000"), Some("10001")));
    }

    #[test]
    fn rewriting_several_strokes_together_keeps_one_waiting_group() {
        let [a, b, c] = [(); 3].map(|_| Uuid::new_v4());
        let start = vec![put(image(Uuid::new_v4(), 0))];
        let saved = rewrite_while_full(&[a, b, c], start, |version| {
            vec![replace(image(a, version)), replace(image(b, version + 1)), replace(image(c, version + 2))]
        });
        assert_eq!(saved.list(List::Items)[..3], [image(a, 10_000), image(b, 10_001), image(c, 10_002)]);
    }

    /// As when a new stroke and an old one change together: the first call adds the new one.
    #[test]
    fn rewriting_a_new_stroke_and_an_old_one_together_keeps_one_waiting_group() {
        let [old, new] = [(); 2].map(|_| Uuid::new_v4());
        let start = vec![put(image(new, 0)), replace(image(old, 0))];
        let saved = rewrite_while_full(&[old], start, |version| {
            vec![replace(image(new, version)), replace(image(old, version)), set("bookmark", version.to_string())]
        });
        assert_eq!(saved.list(List::Items)[0], image(old, 10_000));
        assert_eq!(saved.list(List::Items)[2], image(new, 10_000));
        assert_eq!(saved.field("bookmark"), Some("10000"));
    }

    /// Sends two edits in a row, and says whether the second took the place of the first.
    /// It must be the same right away and after a failed save.
    fn merges(first: &[Change], second: &[Change]) -> bool {
        let page = Uuid::new_v4();
        let mut at_once = Queue::default();
        send(&mut at_once, page, first.to_vec());
        send(&mut at_once, page, second.to_vec());
        let mut later = Queue::default();
        send(&mut later, page, first.to_vec());
        let tried = later.sent;
        later.start_batch();
        send(&mut later, page, second.to_vec());
        assert_eq!(later.waiting.len(), 2, "the copy being written is left alone");
        finish(&mut later, Outcome { trouble: Some(Error::Full), ..Outcome::default() }, tried);
        for queue in [&at_once, &later] {
            assert_eq!(queue.waiting.back().unwrap().changes, second);
            assert_eq!(queue.waiting[0].number, 1);
        }
        assert_eq!(at_once.waiting.len(), later.waiting.len());
        at_once.waiting.len() == 1
    }

    #[test]
    fn only_edits_that_share_one_fate_merge() {
        let [a, b, c] = [(); 3].map(|_| Uuid::new_v4());
        let good = |id, version| replace(image(id, version));
        let bad = |id| replace(Entry::parse(&format!(r#"{{"kind":"stroke","id":"{id}"}}"#)).unwrap());
        let typed = |id| replace(Entry::parse(&format!(r#"{{"kind":"line","line":"{id}"}}"#)).unwrap());
        let no_id = replace(Entry::parse(r#"{"kind":"image"}"#).unwrap());
        let line = Change::Replace { list: List::Lines, entry: image(a, 1) };
        let unset = |field: &str| Change::Set { field: field.into(), json: None };
        let page_size = |width: usize| set("size", format!(r#"{{"width":{width},"height":9}}"#));
        let file =
            |page: usize| set("paper", format!(r#"{{"kind":"file","file":"{}","page":{page}}}"#, "a".repeat(64)));

        for (first, second) in [
            (vec![good(a, 1), good(b, 1)], vec![good(a, 2), good(b, 2)]),
            (vec![set("bookmark", "1")], vec![unset("bookmark")]),
            (vec![unset("bookmark")], vec![set("bookmark", "1")]),
            (vec![set("paper", paper(1, Some(5)))], vec![set("paper", paper(2, Some(5)))]),
            (vec![file(1)], vec![file(2)]),
            (vec![page_size(7), file(1)], vec![page_size(7), file(2)]),
        ] {
            assert!(merges(&first, &second), "{first:?} then {second:?}");
        }
        for (first, second) in [
            // Groups that only overlap, or go in another order.
            (vec![good(a, 1), good(b, 1)], vec![good(b, 2), good(c, 2)]),
            (vec![good(a, 1), good(b, 1)], vec![good(a, 2)]),
            (vec![good(a, 1)], vec![good(a, 2), good(b, 2)]),
            (vec![good(a, 1), good(b, 1)], vec![good(b, 2), good(a, 2)]),
            (vec![good(a, 1), good(a, 2)], vec![good(a, 3), good(a, 4)]),
            // One bad member, in the older or the newer group.
            (vec![good(a, 1), bad(b)], vec![good(a, 2), bad(b)]),
            (vec![good(a, 1), set("bookmark", "{")], vec![good(a, 2), set("bookmark", "1")]),
            (vec![good(a, 1), set("bookmark", "1")], vec![good(a, 2), set("bookmark", "{")]),
            (vec![good(a, 1), set("id", "1")], vec![good(a, 2), set("id", "2")]),
            (vec![no_id.clone(), good(a, 1)], vec![no_id, good(a, 2)]),
            // Another kind or list.
            (vec![good(a, 1), good(b, 1)], vec![typed(a), good(b, 2)]),
            (vec![good(a, 1), good(b, 1)], vec![line, good(b, 2)]),
            // Two different fields, alone or in a group.
            (vec![set("bookmark", "1")], vec![set("newer", "1")]),
            (vec![set("bookmark", "1"), set("newer", "1")], vec![set("bookmark", "2")]),
            // A paper or size that is refused, or that may fit where the other doesn't.
            (vec![set("paper", "{}")], vec![set("paper", paper(1, None))]),
            (vec![set("paper", paper(1, None))], vec![set("paper", "{}")]),
            (vec![set("paper", paper(1, None))], vec![unset("paper")]),
            (vec![set("paper", paper(1, None))], vec![set("paper", paper(1, Some(5)))]),
            (vec![set("paper", paper(1, Some(5)))], vec![set("paper", paper(1, Some(6)))]),
            (vec![set("paper", paper(1, None))], vec![file(1)]),
            (vec![page_size(7)], vec![page_size(8)]),
            (vec![page_size(7)], vec![set("size", "null")]),
            // Adding and removing never merge, and neither do empty edits.
            (vec![put(image(a, 1)), good(b, 1)], vec![put(image(a, 2)), good(b, 2)]),
            (vec![put(image(a, 1)), good(b, 1)], vec![good(a, 2), good(b, 2)]),
            (vec![], vec![]),
        ] {
            assert!(!merges(&first, &second), "{first:?} then {second:?}");
        }
    }

    /// The queue and the store must agree on every setting. If the queue let in one that the
    /// store refuses, it could take the place of a good one, and the good one would be lost.
    #[test]
    fn a_setting_the_store_refuses_never_takes_the_place_of_a_good_one() {
        let file = |name: &str, page: &str| Some(format!(r#"{{"kind":"file","file":"{name}","page":{page}}}"#));
        let text = |json: &str| Some(json.to_owned());
        let print = "a".repeat(64);
        let lined =
            r##"{"kind":"plain","color":"#ffffffff","pattern":"lined","patternColor":"#0000ffff","spacing":9}"##;

        let mut fine = vec![
            ("size", text("null")),
            ("size", text(" null ")),
            ("size", text(r#"{"width":1,"height":1000000000}"#)),
            ("size", text(r#"{ "width": 7, "height": 9, "newer": [1, "a b"] }"#)),
            ("paper", text(PAPER)),
            ("paper", text(lined)),
            ("paper", Some(paper(1, Some(5)))),
            ("paper", file(&print, "1")),
            // Only a newer app knows these.
            ("paper", text(r#"{"kind":"newer","margin":"wide"}"#)),
            ("paper", text(r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","newer":{"a":1}}"##)),
            ("newer", text(r#"{"a":[1,2]}"#)),
            ("newer", None),
            ("bookmark", text("true")),
            ("bookmark", None),
        ];
        let mut refused = vec![
            ("size", None),
            ("size", text("")),
            ("size", text("{}")),
            ("size", text("7")),
            ("size", text("\u{a0}null")),
            ("size", text("null null")),
            ("size", text(r#"{"width":7}"#)),
            ("size", text(r#"{"width":0,"height":9}"#)),
            ("size", text(r#"{"width":-7,"height":9}"#)),
            ("size", text(r#"{"width":7.5,"height":9}"#)),
            ("size", text(r#"{"width":1000000001,"height":9}"#)),
            ("size", text(r#"{"width":"7","height":9}"#)),
            ("size", text(r#"{"width":7,"width":7,"height":9}"#)),
            ("paper", None),
            ("paper", text("null")),
            ("paper", text("{}")),
            ("paper", text(r#"{"kind":7}"#)),
            ("paper", text(r##"{"kind":"plain","color":"white","pattern":"blank"}"##)),
            ("paper", text(r##"{"kind":"plain","color":"#ffffffff","pattern":"newer"}"##)),
            ("paper", text(r##"{"kind":"plain","color":"#ffffffff","pattern":"lined"}"##)),
            ("paper", text(r##"{"kind":"plain","color":"#ffffffff","pattern":"blank","spacing":9}"##)),
            ("paper", Some(paper(1, Some(0)))),
            ("paper", file("../secret", "1")),
            ("paper", file(&"A".repeat(64), "1")),
            ("paper", file(&print, "0")),
            ("newer", text("{")),
            ("bookmark", text("")),
        ];
        for field in ["format", "version", "id", "created", "changed", "items", "lines", "hints"] {
            refused.push((field, text("1")));
            refused.push((field, None));
        }
        // A field whose name only looks like one of those is free to use.
        fine.push(("Size", text("7")));

        let (_folder, library, page) = library_with_page();
        for (is_fine, settings) in [(true, fine), (false, refused)] {
            for (field, json) in settings {
                let setting = Change::Set { field: field.into(), json: json.clone() };
                // Start from a page that any good setting fits.
                let start = [set("size", r#"{"width":70,"height":90}"#), set("paper", PAPER)];
                let edit = Edit::new(page, [start.as_slice(), std::slice::from_ref(&setting)].concat());
                let stored = library.store().apply(std::iter::once(&edit)).unwrap().pop();
                let checked = check_setting(field, json.as_deref());
                assert_eq!(stored.is_none(), is_fine, "the store, for {setting:?}");
                match (checked, stored) {
                    (Ok(json), None) => {
                        assert_eq!(library.page(page).unwrap().field(field), json.as_deref());
                        // The queue knows it's fine too, so a newer copy takes the older one's place.
                        let setting = std::slice::from_ref(&setting);
                        assert!(merges(setting, setting), "{setting:?}");
                    }
                    (Err(why), Some((_, stored_why))) => {
                        assert_eq!(why, stored_why, "{setting:?}");
                        let good = match field {
                            "size" => set("size", "null"),
                            "paper" => set("paper", PAPER),
                            _ => set(field, "1"),
                        };
                        assert!(!merges(std::slice::from_ref(&good), std::slice::from_ref(&setting)), "{setting:?}");
                        assert!(!merges(std::slice::from_ref(&setting), &[good]), "{setting:?}");
                    }
                    (checked, stored) => panic!("{setting:?}: the check says {checked:?}, the store {stored:?}"),
                }
            }
        }
    }

    /// Each of these two is fine alone. Only the page they end up on can tell.
    #[test]
    fn a_file_as_paper_never_takes_the_place_of_a_whiteboards_own_paper() {
        let (_folder, library, page) = library_with_page();
        let file = set("paper", format!(r#"{{"kind":"file","file":"{}","page":1}}"#, "a".repeat(64)));
        let good = set("paper", paper(1, None));
        library.shared.store().db.pragma_update(None, "max_page_count", 1).unwrap();
        write_some(&library, page);
        library.save().unwrap_err();
        library.change(page, vec![good]);
        library.change(page, vec![file.clone()]);
        assert_eq!(library.shared.queue().waiting.len(), 3);

        library.shared.store().db.pragma_update(None, "max_page_count", 1_000_000).unwrap();
        library.save().unwrap();
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].changes, [file]);
        assert_eq!(library.page(page).unwrap().field("paper"), Some(paper(1, None).as_str()));
    }

    /// If a merged edit got a newer number, `save` would take the old one for saved.
    #[test]
    fn save_still_waits_for_an_edit_that_was_merged() {
        let (folder, library, page) = library_with_page();
        let big = |version: usize| {
            let mut noise = String::new();
            for _ in 0..2000 {
                noise.push_str(&Uuid::new_v4().to_string());
            }
            vec![set("bookmark", version.to_string()), set("noise", format!("\"{noise}\""))]
        };
        let newest = big(3);
        // Holding the store stops the saver after it has taken its batch.
        let store = library.shared.store();
        store.set_full(true);
        library.change(page, big(1));
        wait_until_taken(&library);
        library.change(page, big(2));
        std::thread::scope(|scope| {
            let saving = scope.spawn(|| library.save());
            let started = std::time::Instant::now();
            while !library.shared.queue().hurry {
                assert!(started.elapsed() < Duration::from_secs(20), "save never began");
                std::thread::sleep(Duration::from_millis(1));
            }
            // From here on, `save` promises that the second edit is on the disk.
            library.change(page, newest.clone());
            drop(store);
            assert_eq!(saving.join().unwrap(), Err(Error::Full));
        });
        assert_eq!(Store::open(folder.path()).unwrap().page(page).unwrap().field("bookmark"), None);
        assert_eq!(waiting(&library), [newest]);
        assert_eq!(library.shared.queue().waiting[0].number, 1);
        library.shared.store().set_full(false);
        library.save().unwrap();
        assert_eq!(library.page(page).unwrap().field("bookmark"), Some("3"));
    }

    /// What an edit touches, in words, so that this doesn't lean on the code it tests.
    fn touched(changes: &[Change]) -> Vec<String> {
        let mut touched = vec![];
        for change in changes {
            touched.push(match change {
                Change::Add { list, entry, .. } => format!("add {list:?} {:?}", entry.id()),
                Change::Replace { list, entry } => format!("replace {list:?} {:?} {:?}", entry.id(), entry.kind()),
                Change::Remove { list, id } => format!("remove {list:?} {id}"),
                Change::Set { field, .. } => format!("set {field}"),
            });
        }
        touched
    }

    /// Everything on a page except when it was changed.
    fn content(library: &Library, page: Uuid) -> Option<Vec<String>> {
        let page = library.shared.store().page(page).ok()?;
        let mut content = vec![];
        for list in List::ALL {
            content.push(format!("{list:?}: {:?}", page.list(list)));
        }
        for field in ["bookmark", "newer", "size", "paper"] {
            content.push(format!("{field}: {:?}", page.field(field)));
        }
        Some(content)
    }

    /// Like `merging_random_edits_changes_nothing_you_can_see`, for groups and settings. It
    /// also looks at the disk after every save, because the app can be killed there: the
    /// page must be as it was after one of the edits, never something in between.
    #[test]
    fn merging_random_groups_and_settings_changes_nothing_you_can_see() {
        let mut seed: u64 = 25;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        let (mut merged_groups, mut merged_sets, mut not_reported, mut version) = (0, 0, 0, 0);
        for _ in 0..40 {
            let (_plain_folder, plain, _) = library_with_page();
            let (_folder, library, _) = library_with_page();
            let stored = [(); 2].map(|_| Page::blank(r#"{"width":100,"height":100}"#, PAPER).unwrap());
            plain.new_notebook("Two", None, None, &stored).unwrap();
            library.new_notebook("Two", None, None, &stored).unwrap();
            // The last page isn't in the library, so every edit to it is rejected.
            let pages = [stored[0].id(), stored[1].id(), Uuid::new_v4()];
            let ids = [(); 3].map(|_| Uuid::new_v4());
            for page in &pages[..2] {
                // The third one is missing, so replacing it is rejected.
                let edit = Edit::new(*page, vec![put(image(ids[0], 0)), put(image(ids[1], 0))]);
                for one in [&plain, &library] {
                    assert!(one.shared.store().apply(std::iter::once(&edit)).unwrap().is_empty());
                }
            }
            let mut history: Vec<Vec<_>> = pages.iter().map(|page| vec![content(&plain, *page)]).collect();
            let mut on_disk = [0, 0, 0];
            let mut expected: Vec<Rejected> = vec![];
            let mut queue = Queue::default();
            // What each change does: a number for the sort, and one for the entry.
            let mut shape: Vec<(usize, usize)> = vec![(0, 0)];
            let mut at = 0;
            let mut held = None;

            for step in 0..60 {
                if random(4) == 0 {
                    shape.clear();
                    for _ in 0..1 + random(3) {
                        shape.push((random(12), random(8).min(7) % 3));
                    }
                }
                if random(6) == 0 {
                    at = [0, 0, 0, 1, 1, 2][random(6)];
                }
                let mut changes = vec![];
                for (sort, which) in &shape {
                    version += 1;
                    let id = ids[*which];
                    changes.push(match sort {
                        0..=3 => replace(image(id, version)),
                        4 => {
                            replace(Entry::parse(&format!(r#"{{"kind":"line","line":"{id}","v":{version}}}"#)).unwrap())
                        }
                        5 => Change::Replace { list: List::Lines, entry: image(id, version) },
                        6 => put(image([id, Uuid::new_v4()][random(2)], version)),
                        7 => Change::Remove { list: List::Items, id },
                        8 | 9 => match random(8) {
                            0 => set("bookmark", "{"),
                            1 => Change::Set { field: "bookmark".into(), json: None },
                            _ => set(["bookmark", "newer"][sort - 8], version.to_string()),
                        },
                        10 => set("paper", paper(version, [None, Some(50), Some(150)][random(3)])),
                        _ => {
                            let width = [100, 100, 200, 40][random(4)];
                            set("size", format!(r#"{{"width":{width},"height":{version}}}"#))
                        }
                    });
                }
                let page = pages[at];
                let before = queue.waiting.len();
                send(&mut queue, page, changes.clone());
                if queue.waiting.len() == before {
                    match changes[..] {
                        [Change::Replace { .. }] => {}
                        [Change::Set { .. }] => merged_sets += 1,
                        _ => merged_groups += 1,
                    }
                }
                let edit = Edit::new(page, changes.clone());
                if let Some((_, why)) = plain.shared.store().apply(std::iter::once(&edit)).unwrap().pop() {
                    expected.push(Rejected { page, changes, why });
                }
                history[at].push(content(&plain, page));

                // A save begins, more edits arrive, and then it ends in one of three ways.
                match held.take() {
                    None if step == 59 || random(6) == 0 => held = Some((queue.start_batch(), queue.sent)),
                    Some((batch, tried)) if random(3) > 0 => {
                        let mut outcome = Outcome::default();
                        let mut saved: Vec<Arc<Edit>> = batch;
                        match random(3) {
                            0 => {
                                saved.clear();
                                outcome.trouble = Some(Error::Full);
                            }
                            1 => {
                                // Only the first few fitted on the device.
                                saved.truncate(random(saved.len() + 1));
                                outcome.trouble = Some(Error::Full);
                            }
                            _ => {}
                        }
                        library.shared.try_to_save(&saved, &mut outcome).unwrap();
                        drop(saved);
                        finish(&mut queue, outcome, tried);
                        for (i, page) in pages.iter().enumerate() {
                            let now = content(&library, *page);
                            let found = history[i][on_disk[i]..].iter().position(|then| *then == now);
                            on_disk[i] += found.expect("the disk holds a page that never was");
                        }
                    }
                    other => held = other,
                }
                let mut last = 0;
                for edit in &queue.waiting {
                    assert!(edit.number > last && edit.number <= queue.sent, "the numbers must stay in order");
                    last = edit.number;
                }
            }
            drop(held);
            let tried = queue.sent;
            let batch = queue.start_batch();
            let mut outcome = Outcome::default();
            library.shared.try_to_save(&batch, &mut outcome).unwrap();
            queue.end_batch(outcome, tried);
            assert!(queue.waiting.is_empty());
            for page in pages {
                assert_eq!(content(&library, page), content(&plain, page));
            }

            // Every rejected edit comes back as it was sent, or a newer copy of all of it does.
            let same = |a: &Rejected, b: &Rejected| a.page == b.page && a.changes == b.changes && a.why == b.why;
            for rejected in &queue.rejected {
                assert!(expected.iter().any(|other| same(other, rejected)), "{rejected:?} was fine");
            }
            for (i, rejected) in expected.iter().enumerate() {
                if queue.rejected.iter().any(|other| same(other, rejected)) {
                    continue;
                }
                not_reported += 1;
                let newer = expected[i + 1..].iter().any(|newer| {
                    newer.page == rejected.page
                        && newer.why == rejected.why
                        && touched(&newer.changes) == touched(&rejected.changes)
                        && queue.rejected.iter().any(|other| same(other, newer))
                });
                assert!(newer, "{rejected:?} was never reported");
            }
        }
        let proof = format!("{merged_groups} groups, {merged_sets} sets, {not_reported} rejected ones merged");
        assert!(merged_groups > 100 && merged_sets > 50 && not_reported > 20, "this proved little: {proof}");
    }

    /// Adds this many small strokes, one edit each, as a pen would.
    fn write_strokes(library: &Library, page: Uuid, count: usize) -> Vec<Entry> {
        let mut strokes = vec![];
        for _ in 0..count {
            let json = format!(
                r##"{{"kind":"stroke","id":"{}","tool":"pen","color":"#1a1a1aff","width":140,"dash":"solid","start":1,"points":{{"x":[1],"y":[1],"t":[0]}}}}"##,
                Uuid::new_v4()
            );
            let entry = Entry::parse(&json).unwrap();
            library.change(page, vec![put(entry.clone())]);
            strokes.push(entry);
        }
        strokes
    }

    /// A library on a full device, and the ink that no longer fits on its page.
    fn full_library() -> (tempfile::TempDir, Library, Uuid, Vec<Entry>) {
        let (folder, library, page) = library_with_page();
        library.shared.store().set_full(true);
        // This one is too big to fit, so everything after it on the page has to wait.
        write_some(&library, page);
        let strokes = write_strokes(&library, page, 50);
        assert_eq!(library.save(), Err(Error::Full));
        (folder, library, page, strokes)
    }

    /// Ends the saver, so that a test can do its work by hand. On a full device it gives up
    /// when the library closes. Otherwise it could save the same edits at the same time.
    fn stop_saver(library: &Library) {
        library.shared.queue().closing = true;
        library.shared.news.notify_all();
        let started = std::time::Instant::now();
        while !library.saver.as_ref().unwrap().is_finished() {
            assert!(started.elapsed() < Duration::from_secs(20), "the saver never stopped");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_page_with_unsaved_ink_reopens_with_that_ink() {
        let (folder, library, page, strokes) = full_library();
        for _ in 0..2 {
            let shown = library.page(page).unwrap();
            assert_eq!(shown.list(List::Items)[1..], strokes);
            assert!(shown.has_unsaved_changes(), "the app must be able to tell");
            Page::parse(&shown.to_json()).unwrap();
        }
        let on_disk = Store::open(folder.path()).unwrap().page(page).unwrap();
        assert!(on_disk.list(List::Items).is_empty(), "looking at a page must not count as saving it");
        assert_eq!(library.trouble(), Some(Error::Full));

        library.shared.store().set_full(false);
        library.save().unwrap();
        let saved = library.page(page).unwrap();
        assert_eq!(saved.list(List::Items)[1..], strokes);
        assert!(!saved.has_unsaved_changes());
        assert!(library.take_rejected().is_empty());
        drop(library);
        assert_eq!(Library::open(folder.path()).unwrap().page(page).unwrap(), saved);
    }

    #[test]
    fn unsaved_edits_of_every_sort_show_in_order() {
        let (_folder, library, page, strokes) = full_library();
        let first = strokes[0].id().unwrap();
        let last = strokes[49].id().unwrap();
        let new = image(Uuid::new_v4(), 1);
        let red = strokes[49].with("color", r##""#ff0000ff""##).unwrap();
        library.change(page, vec![Change::Remove { list: List::Items, id: first }]);
        library.change(page, vec![replace(red.clone())]);
        library.change(page, vec![Change::Add { list: List::Items, entry: new.clone(), place: Place::After(last) }]);
        library.change(page, vec![Change::Set { field: "bookmark".into(), json: Some(r#"{"note":""}"#.into()) }]);
        let shown = library.page(page).unwrap();
        let items = shown.list(List::Items);
        assert_eq!(items[1..49], strokes[1..49]);
        assert_eq!(items[49..], [red, new]);
        assert_eq!(shown.field("bookmark"), Some(r#"{"note":""}"#));

        library.shared.store().set_full(false);
        library.save().unwrap();
        let saved = library.page(page).unwrap();
        assert_eq!(saved.list(List::Items), shown.list(List::Items));
        assert_eq!(saved.field("bookmark"), shown.field("bookmark"));
    }

    /// The reader sees what the page will be, so an edit that will be refused is left out.
    #[test]
    fn an_edit_that_will_be_rejected_is_not_shown() {
        let (_folder, library, page, strokes) = full_library();
        let extra = image(Uuid::new_v4(), 1);
        let missing = Change::Remove { list: List::Items, id: Uuid::new_v4() };
        let group = vec![put(extra.clone()), missing];
        library.change(page, group.clone());
        let after = write_strokes(&library, page, 1);
        let shown = library.page(page).unwrap();
        assert_eq!(shown.list(List::Items)[1..51], strokes);
        assert_eq!(shown.list(List::Items)[51..], after);
        assert!(library.take_rejected().is_empty(), "looking doesn't reject anything");

        library.shared.store().set_full(false);
        library.save().unwrap();
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].changes, group, "the ink still comes back to the app");
        assert_eq!(library.page(page).unwrap().list(List::Items), shown.list(List::Items));
    }

    #[test]
    fn a_page_open_twice_shows_the_same_unsaved_ink() {
        let (_folder, library, page, strokes) = full_library();
        std::thread::scope(|scope| {
            let left = scope.spawn(|| library.page(page).unwrap());
            let right = scope.spawn(|| library.page(page).unwrap());
            let (left, right) = (left.join().unwrap(), right.join().unwrap());
            assert_eq!(left.list(List::Items), right.list(List::Items));
            assert_eq!(left.list(List::Items)[1..], strokes);
        });
        // Ink from one side shows on the other when it opens the page again.
        let more = write_strokes(&library, page, 1);
        assert_eq!(library.page(page).unwrap().list(List::Items)[51..], more);
    }

    #[test]
    fn a_deleted_page_keeps_its_unsaved_ink() {
        let (folder, library, page, strokes) = full_library();
        // The device has no room to note the deletion either, so do it from outside.
        let db = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        db.execute("UPDATE page SET deleted = 1", []).unwrap();
        drop(db);
        assert_eq!(library.page(page).unwrap().list(List::Items)[1..], strokes);
        library.shared.store().set_full(false);
        library.save().unwrap();
        library.restore_pages(&[page]).unwrap();
        assert_eq!(library.page(page).unwrap().list(List::Items)[1..], strokes);
        assert!(library.take_rejected().is_empty());
    }

    #[test]
    fn a_page_that_was_never_stored_does_not_open_and_its_ink_comes_back() {
        let (_folder, library, _, _) = full_library();
        let missing = Uuid::new_v4();
        let ink = write_strokes(&library, missing, 1);
        assert_eq!(library.page(missing), Err(Error::NoSuchPage(missing)));
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert_eq!((rejected[0].page, &rejected[0].changes), (missing, &vec![put(ink[0].clone())]));
    }

    /// The disk already has the edits, but the queue hasn't heard yet.
    #[test]
    fn an_edit_that_was_just_saved_is_not_shown_twice() {
        let (_folder, library, page, strokes) = full_library();
        stop_saver(&library);
        library.shared.store().set_full(false);
        // Do what the saver does, but stop before it ends the batch.
        let batch: Vec<Arc<Edit>> = library.shared.queue().waiting.iter().cloned().collect();
        assert_eq!(batch.len(), 51);
        let mut outcome = Outcome::default();
        library.shared.try_to_save(&batch, &mut outcome).unwrap();
        let shown = library.shared.read(page).unwrap();
        assert_eq!(shown.list(List::Items)[1..], strokes);
        assert!(!shown.has_unsaved_changes(), "all of it is on the disk");
    }

    /// Opens a page over and over while the device fills up and gets room again. Every
    /// stroke sent before a look must show exactly once, and the pen must never wait.
    #[test]
    fn opening_a_page_while_it_is_being_saved_never_loses_or_repeats_ink() {
        let (_folder, library, page) = library_with_page();
        let sent = Mutex::new(Vec::<Entry>::new());
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for i in 0..300 {
                    let started = std::time::Instant::now();
                    let new = write_strokes(&library, page, 1);
                    assert!(started.elapsed() < Duration::from_millis(500), "the pen waited");
                    sent.lock().unwrap().extend(new);
                    if i % 20 == 0 {
                        library.shared.store().set_full(i % 40 == 0);
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                library.shared.store().set_full(false);
                done.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                let before = sent.lock().unwrap().clone();
                // Straight to the read, without the save that `Library::page` tries first.
                let shown = library.shared.read(page).unwrap();
                assert!(shown.list(List::Items).starts_with(&before));
            }
        });
        library.save().unwrap();
        let saved = library.page(page).unwrap();
        assert_eq!(saved.list(List::Items), sent.into_inner().unwrap());
        assert!(!saved.has_unsaved_changes());
        assert!(library.take_rejected().is_empty());
    }

    /// One bad change refuses its whole group, in the preview as in the real save. Until
    /// that is settled, the page must not look as if everything is on the disk.
    #[test]
    fn a_page_says_so_when_the_only_waiting_group_will_be_rejected() {
        let (folder, library, page) = library_with_page();
        let lock = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        let group = vec![put(image(Uuid::new_v4(), 1)), Change::Remove { list: List::Items, id: Uuid::new_v4() }];
        library.change(page, group.clone());
        let shown = library.page(page).unwrap();
        assert!(shown.list(List::Items).is_empty(), "a refused group isn't shown in part");
        assert!(shown.has_unsaved_changes(), "its ink is still only in memory");
        assert!(library.take_rejected().is_empty(), "it hasn't been refused yet");
        assert_eq!(library.shared.queue().waiting.len(), 1);

        drop(lock);
        library.save().unwrap();
        let rejected = library.take_rejected();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].changes, group, "all of its ink comes back to the app");
        let saved = library.page(page).unwrap();
        assert_eq!(saved.list(List::Items), shown.list(List::Items));
        assert!(!saved.has_unsaved_changes());
    }

    /// The store has refused an edit, but `take_rejected` can't give it back yet.
    #[test]
    fn a_page_says_so_while_a_rejected_change_is_on_its_way_back() {
        let (_folder, library, page, _) = full_library();
        library.change(page, vec![Change::Remove { list: List::Items, id: Uuid::new_v4() }]);
        stop_saver(&library);
        library.shared.store().set_full(false);
        let batch: Vec<Arc<Edit>> = library.shared.queue().waiting.iter().cloned().collect();
        let mut outcome = Outcome::default();
        library.shared.try_to_save(&batch, &mut outcome).unwrap();
        assert_eq!(outcome.rejected.len(), 1);
        let shown = library.shared.read(page).unwrap();
        assert_eq!(shown.list(List::Items).len(), 51);
        assert!(shown.has_unsaved_changes());
    }

    #[test]
    fn a_library_locked_by_something_else_still_shows_unsaved_ink() {
        let (folder, library, page) = library_with_page();
        let lock = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        let strokes = write_strokes(&library, page, 3);
        let shown = library.page(page).unwrap();
        assert_eq!(shown.list(List::Items), strokes);
        assert!(shown.has_unsaved_changes());
        drop(lock);
        library.save().unwrap();
        assert_eq!(library.page(page).unwrap().list(List::Items), strokes);
    }

    #[test]
    fn a_side_file_with_ink_is_never_thrown_away() {
        let folder = tempfile::tempdir().unwrap();
        let wal = folder.path().join("library.sqlite-wal");
        std::fs::write(&wal, "ink").unwrap();
        assert!(matches!(Library::open(folder.path()), Err(Error::Damaged(_))));
        assert_eq!(std::fs::read(&wal).unwrap(), b"ink");
    }
}
