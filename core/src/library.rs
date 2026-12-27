//! Autosave. Changes are saved on a thread of their own, so the pen never
//! waits for the disk.

use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use uuid::Uuid;

use crate::store::{Edit, Store};
use crate::{Change, Error, Page, Result};

/// How long to wait before trying again when the device can't save.
const RETRY: Duration = Duration::from_secs(1);

/// After this many pages fail in a row, the device is the problem, not the pages.
const GIVE_UP: usize = 20;

/// Everything one person has stored in Nibla, kept in one folder.
///
/// [`Library::change`] returns at once and the change is saved moments later.
/// If the device is full, changes wait in memory and Nibla keeps trying.
pub struct Library {
    shared: Arc<Shared>,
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
    /// Counts every edit ever sent. The newest edit has this number.
    sent: u64,
    /// Counts failed attempts, so that `save` can tell when one fails.
    failures: u64,
    trouble: Option<Error>,
    /// Someone is waiting, so try again now.
    hurry: bool,
    closing: bool,
    rejected: Vec<Rejected>,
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
        Ok(Library { shared, saver: Some(saver) })
    }

    /// Adds a new or imported page. It's on the disk when this returns.
    pub fn add_page(&self, page: &Page) -> Result<()> {
        self.shared.store().add_page(page)
    }

    /// Reads a page, including any changes still waiting to be saved.
    pub fn page(&self, id: Uuid) -> Result<Page> {
        // If the device is full, pages without waiting changes can still be read.
        if self.shared.queue().waiting.iter().any(|edit| edit.page == id) {
            self.save()?;
        }
        self.shared.store().page(id)
    }

    /// Every page in the library, in the order they were added.
    pub fn page_ids(&self) -> Result<Vec<Uuid>> {
        self.shared.store().page_ids()
    }

    /// Changes a page. Returns at once, before anything is saved.
    pub fn change(&self, page: Uuid, changes: Vec<Change>) {
        let mut queue = self.shared.queue();
        queue.sent += 1;
        let number = queue.sent;
        queue.waiting.push_back(Arc::new(Edit { number, page, changes }));
        self.shared.news.notify_all();
    }

    /// Waits until every change so far is on the disk. Call this when the app
    /// goes to the background. After an error, the changes are kept and tried again.
    ///
    /// Rejected changes count as dealt with, so check [`Library::take_rejected`] too.
    pub fn save(&self) -> Result<()> {
        let mut queue = self.shared.queue();
        let (target, failures) = (queue.sent, queue.failures);
        while queue.waiting.front().is_some_and(|edit| edit.number <= target) {
            if let Some(error) = queue.trouble.clone().filter(|_| queue.failures > failures) {
                return Err(error);
            }
            queue.hurry = true;
            self.shared.news.notify_all();
            queue = self.shared.wait(queue);
        }
        Ok(())
    }

    /// Why changes aren't being saved right now, if they aren't. The app should show this.
    pub fn trouble(&self) -> Option<Error> {
        self.shared.queue().trouble.clone()
    }

    /// Hands over the changes that couldn't be made since the last call.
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
            // Everything waiting is saved in one go, so a slow disk can't fall behind.
            let batch: Vec<Arc<Edit>> = queue.waiting.iter().cloned().collect();
            drop(queue);

            let outcome = self.save_batch(&batch);

            let mut queue = self.queue();
            queue.waiting.retain(|edit| !outcome.finished.contains(&edit.number));
            queue.rejected.extend(outcome.rejected);
            queue.failures += u64::from(outcome.trouble.is_some());
            queue.trouble = outcome.trouble;
            self.news.notify_all();
            if queue.trouble.is_some() {
                if queue.closing {
                    return;
                }
                let _ = self.news.wait_timeout_while(queue, RETRY, |q| !q.hurry && !q.closing);
            }
        }
    }

    /// Saves everything in one go if it can. If that fails, saves what it can one by
    /// one, so that a single damaged page can't stop the others from being saved.
    fn save_batch(&self, batch: &[Arc<Edit>]) -> Outcome {
        let mut outcome = Outcome::default();
        if self.try_to_save(batch, &mut outcome).is_ok() {
            return outcome;
        }
        let mut stuck = HashSet::new();
        for edit in batch {
            // Later edits to a stuck page must wait, or they'd be saved out of order.
            if stuck.contains(&edit.page) {
                continue;
            }
            if let Err(error) = self.try_to_save(std::slice::from_ref(edit), &mut outcome) {
                outcome.trouble = Some(error);
                stuck.insert(edit.page);
                if stuck.len() == GIVE_UP {
                    break;
                }
            }
        }
        outcome
    }

    fn try_to_save(&self, edits: &[Arc<Edit>], outcome: &mut Outcome) -> Result<()> {
        // A bug that panics here must not end autosave for good.
        let saved = catch_unwind(AssertUnwindSafe(|| self.store().apply(edits.iter().map(|edit| &**edit))));
        let rejected = saved.unwrap_or_else(|_| Err(Error::Storage("saving crashed".into())))?;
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

    fn library_with_page() -> (tempfile::TempDir, Library, Uuid) {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        let page = Page::blank("null", "{}").unwrap();
        library.add_page(&page).unwrap();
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
        let other = Page::blank("null", "{}").unwrap();
        library.add_page(&other).unwrap();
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
        assert!(library.page(page).is_err(), "it must not show a page with ink missing");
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
    /// Damages one page so that saving to it fails, as a bad spot on the disk would.
    fn damage(folder: &tempfile::TempDir, page: Uuid) {
        let db = rusqlite::Connection::open(folder.path().join("library.sqlite")).unwrap();
        db.execute("UPDATE page SET head = CAST(x'ff' AS TEXT) WHERE id = ?1", [page]).unwrap();
    }

    #[test]
    fn one_damaged_page_does_not_stop_the_others() {
        let (folder, library, bad) = library_with_page();
        let good = Page::blank("null", "{}").unwrap();
        library.add_page(&good).unwrap();
        damage(&folder, bad);
        library.change(bad, vec![Change::Set { field: "bookmark".into(), json: None }]);
        write_some(&library, bad);
        write_some(&library, good.id());
        assert!(library.save().is_err());
        assert!(library.trouble().is_some());
        assert_eq!(library.shared.queue().waiting.len(), 2, "both edits to the bad page wait, in order");
        drop(library);
        assert_eq!(count(&Library::open(folder.path()).unwrap(), good.id()), 1);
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

    #[test]
    fn a_side_file_with_ink_is_never_thrown_away() {
        let folder = tempfile::tempdir().unwrap();
        let wal = folder.path().join("library.sqlite-wal");
        std::fs::write(&wal, "ink").unwrap();
        assert!(matches!(Library::open(folder.path()), Err(Error::Damaged(_))));
        assert_eq!(std::fs::read(&wal).unwrap(), b"ink");
    }
}
