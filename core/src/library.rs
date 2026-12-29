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
use crate::store::{Edit, Store};
use crate::{Change, Error, Page, Result};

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

/// Changes that made no sense, such as removing a stroke that isn't there.
/// This means the app has a bug. They're handed back so that no ink vanishes silently.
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
    /// Puts an edit at the end, or in the place of an older copy of the same entry.
    /// Without this, rewriting one stroke on a full device would fill up the memory.
    fn add(&mut self, mut edit: Edit) {
        self.sent += 1;
        edit.number = self.sent;
        match self.older_copy(&edit) {
            Some(i) if edit.may_take_over(&self.waiting[i]) => self.waiting[i] = take_over(&self.waiting[i], edit),
            _ => self.waiting.push_back(Arc::new(edit)),
        }
    }

    /// Finds a waiting edit that only replaces the same entry as this one.
    ///
    /// It must be the newest edit waiting for that page. If the new edit moved ahead of
    /// any other, ink could be lost: when ink goes from one stroke to another, the stroke
    /// that gives it away must never be saved before the one that gets it.
    fn older_copy(&self, edit: &Edit) -> Option<usize> {
        edit.replaces.as_ref()?;
        let i = self.waiting.iter().rposition(|waiting| waiting.page == edit.page)?;
        let older = &self.waiting[i];
        if older.number > self.saving_through && older.replaces == edit.replaces { Some(i) } else { None }
    }

    fn older_copy_of(&self, edit: &Edit) -> Option<Arc<Edit>> {
        self.older_copy(edit).map(|i| self.waiting[i].clone())
    }

    /// Everything waiting is saved in one go, so a slow disk can't fall behind.
    fn start_batch(&mut self) -> Vec<Arc<Edit>> {
        self.saving_through = self.sent;
        self.waiting.iter().cloned().collect()
    }

    /// Edits that could merge once it's known whether their strokes are broken.
    fn unchecked_copies(&self) -> Vec<Arc<Edit>> {
        let mut newest: HashMap<Uuid, &Arc<Edit>> = HashMap::new();
        let mut unchecked = vec![];
        for edit in &self.waiting {
            match newest.insert(edit.page, edit) {
                Some(older) if edit.replaces.is_some() && edit.replaces == older.replaces => {
                    unchecked.push(older.clone());
                    unchecked.push(edit.clone());
                }
                _ => {}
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
            self.merge_copies();
        }
        self.trouble = outcome.trouble;
    }

    /// Edits that arrived during a save couldn't merge with the ones being written. If
    /// the save failed, they can now. Otherwise each failed try would leave a copy behind.
    fn merge_copies(&mut self) {
        // Where the newest edit of each page is in `kept`.
        let mut newest: HashMap<Uuid, usize> = HashMap::new();
        let mut kept: VecDeque<Arc<Edit>> = VecDeque::new();
        for edit in std::mem::take(&mut self.waiting) {
            let page = edit.page;
            match newest.get(&page) {
                Some(&i) if edit.may_take_over(&kept[i]) => match Arc::try_unwrap(edit) {
                    Ok(edit) => kept[i] = take_over(&kept[i], edit),
                    // Someone still holds it, so it stays as it is until the next try.
                    Err(edit) => {
                        newest.insert(page, kept.len());
                        kept.push_back(edit);
                    }
                },
                _ => {
                    newest.insert(page, kept.len());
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
    /// A `Replace` sent by itself takes the place of an older one of the same entry, if
    /// that is the newest change waiting for the page. So rewriting a stroke on a full
    /// device doesn't fill up the memory. Changes that must be saved together belong in
    /// one call.
    pub fn change(&self, page: Uuid, changes: Vec<Change>) {
        let edit = Edit::new(page, changes);
        let older = self.shared.queue().older_copy_of(&edit);
        if let Some(older) = older {
            // A broken stroke may not take a good one's place, or hide that an older one is
            // broken. Checking a long stroke is slow, so it's only done when it's needed, and
            // never while holding the queue. The answers are remembered in the edits.
            if older.is_sound() {
                edit.is_sound();
            }
        }
        self.shared.queue().add(edit);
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

    /// Hands over the changes that couldn't be made since the last call. If an entry was
    /// replaced several times while waiting, only its newest copy may be here.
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
        let store = self.store();
        // Nothing can be saved while the store is held, so the page and the edits found
        // here belong together. The queue is only held to copy the list, because the pen
        // needs it. Whoever needs both must take the store first, or they could deadlock.
        let queue = self.queue();
        let unsaved = queue.unsaved(id);
        let is_refusing = queue.is_refusing(id);
        drop(queue);
        let mut page = store.page(id)?;
        drop(store);
        page.unsaved = is_refusing;
        if unsaved.is_empty() {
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

            let outcome = self.save_batch(&batch);
            // It may hold old copies of ink, so don't keep it during the pause below.
            drop(batch);
            if outcome.trouble.is_some() {
                self.check_copies();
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

    /// Finds out which waiting copies are broken, without holding the queue meanwhile.
    fn check_copies(&self) {
        let unchecked = self.queue().unchecked_copies();
        for edit in unchecked {
            edit.is_sound();
        }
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
    /// Makes every save to one page fail, as a bad spot on the disk would. The trigger gives
    /// an error that doesn't look like damage, because damage no longer stops a save.
    fn damage(folder: &tempfile::TempDir, page: Uuid) {
        let db = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        let id = page.simple();
        db.execute_batch(&format!(
            "CREATE TRIGGER bad_{id} BEFORE UPDATE ON page WHEN OLD.id = x'{id}'
             BEGIN SELECT abs(-9223372036854775807 - 1); END"
        ))
        .unwrap();
    }

    #[test]
    fn one_damaged_page_does_not_stop_the_others() {
        let (folder, library, bad) = library_with_page();
        let good = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&good)).unwrap();
        damage(&folder, bad);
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
        damage(&folder, bad);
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
        let (folder, library, bad) = library_with_page();
        let good = Page::blank("null", PAPER).unwrap();
        library.new_notebook("Test", None, None, std::slice::from_ref(&good)).unwrap();
        damage(&folder, bad);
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
    fn many_damaged_pages_do_not_stop_a_good_one() {
        let (folder, library, good) = library_with_page();
        let bad: Vec<Page> = (0..GIVE_UP + 5).map(|_| Page::blank("null", PAPER).unwrap()).collect();
        for page in &bad {
            library.new_notebook("Test", None, None, std::slice::from_ref(page)).unwrap();
            damage(&folder, page.id());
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
        if let Some(older) = queue.older_copy_of(&edit) {
            older.is_sound();
            edit.is_sound();
        }
        queue.add(edit);
    }

    /// What the saver does after a try: check first, then end the batch.
    fn finish(queue: &mut Queue, outcome: Outcome, tried: u64) {
        for edit in queue.unchecked_copies() {
            edit.is_sound();
        }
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
                assert!(edit.replaces.is_some() && edit.is_sound(), "{rejected:?} was never reported");
                let newer = expected[i + 1..].iter().any(|newer| {
                    newer.page == rejected.page
                        && Edit::new(newer.page, newer.changes.clone()).replaces == edit.replaces
                        && queue.rejected.iter().any(|other| same(other, newer))
                });
                assert!(newer, "{rejected:?} was never reported");
            }
            rejections += expected.len();
        }
        assert!(merged > 100, "only {merged} of {sent} edits merged, so this proved little");
        assert!(rejections > 100, "only {rejections} edits were rejected, so this proved little");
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
