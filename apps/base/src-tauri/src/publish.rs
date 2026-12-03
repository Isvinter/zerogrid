//! Publishing installed regions to a ZeroGrid server: the commands of the
//! "Server" part of the region list and the queue behind them.
//!
//! Exactly one upload runs at a time; others wait in the queue. A worker
//! thread exists while there is something to do. The queue knows nothing of
//! Tauri: what an upload does and where progress goes is a [`Worker`].

use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use core_app::{App, AppError, PublishOverview, PublishPhase, PublishProgress};
use core_maps::MapsError;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::build::{Builds, blocking};
use crate::error::{CommandError, CommandResult};

/// How long closing the app waits for a cancelled upload to stop (the core
/// stops within about 2 s).
const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);

/// What the queue needs from the outside.
pub trait Worker: Send + Sync + 'static {
    /// Uploads region `id` and blocks until done; see `App::publish_region`.
    fn run(
        &self,
        id: &str,
        replace_newer: bool,
        progress: &mut dyn FnMut(PublishProgress),
        cancel: &AtomicBool,
    ) -> Result<(), CommandError>;
    /// An upload made progress.
    fn progress(&self, progress: &PublishProgress);
    /// An entry ended: done, failed or cancelled. Once per entry.
    fn done(&self, id: &str, result: Result<(), CommandError>);
}

struct Entry {
    id: String,
    replace_newer: bool,
}

struct Running {
    id: String,
    progress: PublishProgress,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Entry>,
    running: Option<Running>,
    /// Whether a worker thread exists (or is about to).
    thread: bool,
    /// Regions being downloaded: they must not be published meanwhile.
    downloading: HashSet<String>,
}

impl State {
    fn publishing(&self, id: &str) -> bool {
        self.running.as_ref().is_some_and(|r| r.id == id) || self.waiting.iter().any(|e| e.id == id)
    }
}

struct Inner<W> {
    worker: W,
    state: Mutex<State>,
    /// Told when the worker thread ends.
    ended: Condvar,
}

pub struct Publisher<W: Worker> {
    inner: Arc<Inner<W>>,
}

/// Marks a region as being downloaded for as long as it lives.
pub struct DownloadGuard<'a, W: Worker> {
    publisher: &'a Publisher<W>,
    id: String,
}

impl<W: Worker> Drop for DownloadGuard<'_, W> {
    fn drop(&mut self) {
        self.publisher.state().downloading.remove(&self.id);
    }
}

fn busy(id: &str) -> CommandError {
    AppError::from(MapsError::Busy(id.to_owned())).into()
}

impl<W: Worker> Publisher<W> {
    pub fn new(worker: W) -> Self {
        Publisher {
            inner: Arc::new(Inner {
                worker,
                state: Mutex::default(),
                ended: Condvar::new(),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `id` is uploading or waiting to.
    pub fn is_publishing(&self, id: &str) -> bool {
        self.state().publishing(id)
    }

    /// The regions waiting (not the one running), and the one running.
    pub fn snapshot(&self) -> (Vec<String>, Option<PublishProgress>) {
        let state = self.state();
        (
            state.waiting.iter().map(|e| e.id.clone()).collect(),
            state.running.as_ref().map(|r| r.progress.clone()),
        )
    }

    /// Queues `id`; a region that is queued or running already stays as it is.
    /// `refuse` is asked while nothing else changes the queue; if it says yes,
    /// the region is busy elsewhere (being built).
    pub fn enqueue(
        &self,
        id: &str,
        replace_newer: bool,
        refuse: impl FnOnce() -> bool,
    ) -> Result<(), CommandError> {
        let mut state = self.state();
        if state.publishing(id) {
            return Ok(());
        }
        if state.downloading.contains(id) || refuse() {
            return Err(busy(id));
        }
        state.waiting.push_back(Entry {
            id: id.to_owned(),
            replace_newer,
        });
        if !state.thread {
            state.thread = true;
            let inner = Arc::clone(&self.inner);
            let spawned = std::thread::Builder::new()
                .name("publish".to_owned())
                .spawn(move || work(&inner));
            if let Err(e) = spawned {
                state.thread = false;
                state.waiting.pop_back();
                return Err(CommandError::task(&e));
            }
        }
        Ok(())
    }

    /// Stops `id` if it runs, takes it out of the queue if it waits.
    pub fn cancel(&self, id: &str) {
        let removed = {
            let mut state = self.state();
            if let Some(running) = state.running.as_ref().filter(|r| r.id == id) {
                running.cancel.store(true, Ordering::SeqCst);
                false
            } else if let Some(at) = state.waiting.iter().position(|e| e.id == id) {
                state.waiting.remove(at);
                true
            } else {
                false
            }
        };
        if removed {
            self.inner
                .worker
                .done(id, Err(AppError::PublishCancelled.into()));
        }
    }

    /// Marks `id` as being downloaded; refused while it is published.
    pub fn begin_download(&self, id: &str) -> Result<DownloadGuard<'_, W>, CommandError> {
        let mut state = self.state();
        if state.publishing(id) || !state.downloading.insert(id.to_owned()) {
            return Err(busy(id));
        }
        Ok(DownloadGuard {
            publisher: self,
            id: id.to_owned(),
        })
    }

    /// Forgets what waits, cancels what runs and waits a while for it to stop.
    pub fn shutdown(&self, wait: Duration) {
        let mut state = self.state();
        state.waiting.clear();
        if let Some(running) = state.running.as_ref() {
            running.cancel.store(true, Ordering::SeqCst);
        }
        let _ = self
            .inner
            .ended
            .wait_timeout_while(state, wait, |state| state.thread)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// The worker thread: runs what waits, one after the other, then ends.
fn work<W: Worker>(inner: &Inner<W>) {
    let lock = || inner.state.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        let (entry, cancel) = {
            let mut state = lock();
            let Some(entry) = state.waiting.pop_front() else {
                state.thread = false;
                inner.ended.notify_all();
                return;
            };
            let cancel = Arc::new(AtomicBool::new(false));
            state.running = Some(Running {
                id: entry.id.clone(),
                progress: PublishProgress {
                    region: entry.id.clone(),
                    phase: PublishPhase::Uploading,
                    done: 0,
                    total: 0,
                },
                cancel: Arc::clone(&cancel),
            });
            (entry, cancel)
        };
        let mut report = |progress: PublishProgress| {
            if let Some(running) = lock().running.as_mut() {
                running.progress = progress.clone();
            }
            inner.worker.progress(&progress);
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            inner
                .worker
                .run(&entry.id, entry.replace_newer, &mut report, &cancel)
        }))
        .unwrap_or_else(|_| Err(CommandError::task(&"the upload stopped unexpectedly")));
        lock().running = None;
        inner.worker.done(&entry.id, result);
    }
}

// --- Tauri side ---------------------------------------------------------------

/// Runs uploads in the core and tells the page.
pub struct TauriWorker {
    handle: AppHandle,
}

impl TauriWorker {
    pub fn new(handle: AppHandle) -> Self {
        TauriWorker { handle }
    }

    fn emit(&self, event: &str, payload: impl Serialize + Clone) {
        if let Err(e) = self.handle.emit(event, payload) {
            eprintln!("error: cannot emit {event}: {e}");
        }
    }
}

/// Payload of `publish:done`.
#[derive(Debug, Clone, Serialize)]
struct Done {
    region: String,
    error: Option<CommandError>,
}

impl Worker for TauriWorker {
    fn run(
        &self,
        id: &str,
        replace_newer: bool,
        progress: &mut dyn FnMut(PublishProgress),
        cancel: &AtomicBool,
    ) -> Result<(), CommandError> {
        self.handle
            .state::<App>()
            .publish_region(id, replace_newer, progress, cancel)
            .map_err(CommandError::from)
    }

    fn progress(&self, progress: &PublishProgress) {
        self.emit("publish:progress", progress.clone());
    }

    fn done(&self, id: &str, result: Result<(), CommandError>) {
        self.emit(
            "publish:done",
            Done {
                region: id.to_owned(),
                error: result.err(),
            },
        );
    }
}

pub type AppPublisher = Publisher<TauriWorker>;

/// Whether region `id` uploads or waits to. False if Base has no publisher.
pub fn is_publishing(handle: &AppHandle, id: &str) -> bool {
    handle
        .try_state::<AppPublisher>()
        .is_some_and(|publisher| publisher.is_publishing(id))
}

/// Cancels a running upload at exit; waiting ones are dropped.
pub fn shutdown(handle: &AppHandle) {
    if let Some(publisher) = handle.try_state::<AppPublisher>() {
        publisher.shutdown(SHUTDOWN_WAIT);
    }
}

/// What the page needs of the server, and of the queue.
#[derive(Serialize)]
pub struct PublishStatus {
    #[serde(flatten)]
    overview: PublishOverview,
    /// Regions waiting, in order; not the one running.
    queue: Vec<String>,
    running: Option<PublishProgress>,
}

fn status(handle: &AppHandle, overview: PublishOverview) -> PublishStatus {
    let (queue, running) = handle.state::<AppPublisher>().snapshot();
    PublishStatus {
        overview,
        queue,
        running,
    }
}

#[tauri::command]
pub async fn publish_overview(handle: AppHandle) -> CommandResult<PublishStatus> {
    blocking(handle, |handle| {
        let overview = handle.state::<App>().publish_overview()?;
        Ok(status(handle, overview))
    })
    .await
}

/// An empty `key` keeps the stored one.
#[tauri::command]
pub async fn publish_set_target(
    handle: AppHandle,
    address: String,
    key: String,
) -> CommandResult<PublishStatus> {
    blocking(handle, move |handle| {
        let app = handle.state::<App>();
        app.set_publish_target(&address, &key)?;
        Ok(status(handle, app.publish_overview()?))
    })
    .await
}

/// Queues the region and returns at once; the rest arrives as `publish:*` events.
#[tauri::command]
pub async fn publish_start(
    handle: AppHandle,
    id: String,
    replace_newer: bool,
) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let builds = handle.state::<Builds>();
        handle
            .state::<AppPublisher>()
            .enqueue(&id, replace_newer, || builds.is_building(&id))
    })
    .await
}

#[tauri::command]
pub async fn publish_cancel(handle: AppHandle, id: String) -> CommandResult<()> {
    blocking(handle, move |handle| {
        handle.state::<AppPublisher>().cancel(&id);
        Ok(())
    })
    .await
}

/// Takes the region out of the server's catalog; it stays in Base.
#[tauri::command]
pub async fn publish_remove(handle: AppHandle, id: String) -> CommandResult<()> {
    blocking(handle, move |handle| {
        if is_publishing(handle, &id) {
            return Err(busy(&id));
        }
        Ok(handle.state::<App>().unpublish_region(&id)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    #[derive(Default)]
    struct Fake {
        /// Uploads wait for this.
        open: AtomicBool,
        log: Mutex<Vec<String>>,
        active: AtomicUsize,
        most_active: AtomicUsize,
        failing: Vec<&'static str>,
        /// Per region: the code it ended with, or "ok".
        done: Mutex<Vec<(String, String)>>,
    }

    impl Worker for Arc<Fake> {
        fn run(
            &self,
            id: &str,
            _replace_newer: bool,
            progress: &mut dyn FnMut(PublishProgress),
            cancel: &AtomicBool,
        ) -> Result<(), CommandError> {
            self.log.lock().unwrap().push(id.to_owned());
            let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_active.fetch_max(now, Ordering::SeqCst);
            progress(PublishProgress {
                region: id.to_owned(),
                phase: PublishPhase::Uploading,
                done: 1,
                total: 2,
            });
            let mut result = Ok(());
            while !self.open.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    result = Err(AppError::PublishCancelled.into());
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            if result.is_ok() && self.failing.contains(&id) {
                result = Err(AppError::PublishUnreachable.into());
            }
            self.active.fetch_sub(1, Ordering::SeqCst);
            result
        }

        fn progress(&self, _progress: &PublishProgress) {}

        fn done(&self, id: &str, result: Result<(), CommandError>) {
            let code = result.err().map_or("ok", |e| e.code).to_owned();
            self.done.lock().unwrap().push((id.to_owned(), code));
        }
    }

    fn publisher(failing: Vec<&'static str>, open: bool) -> (Publisher<Arc<Fake>>, Arc<Fake>) {
        let fake = Arc::new(Fake {
            open: AtomicBool::new(open),
            failing,
            ..Fake::default()
        });
        (Publisher::new(Arc::clone(&fake)), fake)
    }

    fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "waited for {what}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn never() -> bool {
        false
    }

    fn done_of(fake: &Fake) -> HashMap<String, Vec<String>> {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for (id, code) in fake.done.lock().unwrap().iter() {
            map.entry(id.clone()).or_default().push(code.clone());
        }
        map
    }

    #[test]
    fn runs_in_order_and_never_two_at_once() {
        let (publisher, fake) = publisher(vec![], false);
        for id in ["a", "b", "c"] {
            publisher.enqueue(id, false, never).unwrap();
        }
        wait_for("a to run", || publisher.is_publishing("a"));
        fake.open.store(true, Ordering::SeqCst);
        wait_for("all done", || fake.done.lock().unwrap().len() == 3);
        assert_eq!(*fake.log.lock().unwrap(), ["a", "b", "c"]);
        assert_eq!(fake.most_active.load(Ordering::SeqCst), 1);
        assert!(!publisher.is_publishing("c"));
    }

    #[test]
    fn a_waiting_region_is_cancelled_without_running() {
        let (publisher, fake) = publisher(vec![], false);
        publisher.enqueue("a", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        wait_for("a to run", || publisher.snapshot().1.is_some());
        assert_eq!(publisher.snapshot().0, ["b"]);
        publisher.cancel("b");
        assert!(!publisher.is_publishing("b"));
        assert_eq!(done_of(&fake)["b"], ["publish_cancelled"]);
        fake.open.store(true, Ordering::SeqCst);
        wait_for("a done", || done_of(&fake).contains_key("a"));
        assert_eq!(*fake.log.lock().unwrap(), ["a"]);
    }

    #[test]
    fn a_running_region_is_cancelled_and_the_next_runs() {
        let (publisher, fake) = publisher(vec![], false);
        publisher.enqueue("a", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        wait_for("a to run", || publisher.snapshot().1.is_some());
        publisher.cancel("a");
        wait_for("b to run", || fake.log.lock().unwrap().len() == 2);
        fake.open.store(true, Ordering::SeqCst);
        wait_for("b done", || done_of(&fake).contains_key("b"));
        let done = done_of(&fake);
        assert_eq!(done["a"], ["publish_cancelled"]);
        assert_eq!(done["b"], ["ok"]);
    }

    #[test]
    fn the_same_region_twice_is_queued_once() {
        let (publisher, fake) = publisher(vec![], false);
        publisher.enqueue("a", false, never).unwrap();
        wait_for("a to run", || publisher.snapshot().1.is_some());
        publisher.enqueue("a", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        assert_eq!(publisher.snapshot().0, ["b"]);
        fake.open.store(true, Ordering::SeqCst);
        wait_for("all done", || fake.done.lock().unwrap().len() == 2);
        assert_eq!(*fake.log.lock().unwrap(), ["a", "b"]);
    }

    #[test]
    fn after_an_error_the_next_runs() {
        let (publisher, fake) = publisher(vec!["a"], true);
        publisher.enqueue("a", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        wait_for("both done", || fake.done.lock().unwrap().len() == 2);
        let done = done_of(&fake);
        assert_eq!(done["a"], ["publish_unreachable"]);
        assert_eq!(done["b"], ["ok"]);
    }

    #[test]
    fn the_queue_starts_again_after_it_ran_empty() {
        let (publisher, fake) = publisher(vec![], true);
        publisher.enqueue("a", false, never).unwrap();
        wait_for("a done", || fake.done.lock().unwrap().len() == 1);
        publisher.enqueue("b", false, never).unwrap();
        wait_for("b done", || fake.done.lock().unwrap().len() == 2);
    }

    #[test]
    fn busy_regions_are_refused_in_both_directions() {
        let (publisher, fake) = publisher(vec![], false);
        // Being built.
        let refused = publisher.enqueue("a", false, || true).unwrap_err();
        assert_eq!(refused.code, "region_busy");
        assert!(!publisher.is_publishing("a"));
        // Being downloaded.
        let guard = publisher.begin_download("b").unwrap();
        assert_eq!(
            publisher.enqueue("b", false, never).unwrap_err().code,
            "region_busy"
        );
        drop(guard);
        publisher.enqueue("b", false, never).unwrap();
        // Queued or running: no download.
        wait_for("b to run", || publisher.snapshot().1.is_some());
        publisher.enqueue("c", false, never).unwrap();
        for id in ["b", "c"] {
            assert_eq!(
                publisher.begin_download(id).err().map(|e| e.code),
                Some("region_busy")
            );
        }
        fake.open.store(true, Ordering::SeqCst);
        wait_for("all done", || fake.done.lock().unwrap().len() == 2);
    }

    #[test]
    fn every_entry_is_done_exactly_once() {
        let (publisher, fake) = publisher(vec![], false);
        for id in ["a", "b", "c"] {
            publisher.enqueue(id, false, never).unwrap();
        }
        wait_for("a to run", || publisher.snapshot().1.is_some());
        publisher.cancel("c");
        publisher.cancel("c");
        publisher.cancel("a");
        wait_for("b to run", || fake.log.lock().unwrap().len() == 2);
        fake.open.store(true, Ordering::SeqCst);
        wait_for("b done", || done_of(&fake).contains_key("b"));
        std::thread::sleep(Duration::from_millis(30));
        let done = done_of(&fake);
        assert!(done.values().all(|codes| codes.len() == 1), "{done:?}");
        assert_eq!(done.len(), 3);
    }

    #[test]
    fn shutdown_stops_the_upload_and_drops_the_queue() {
        let (publisher, fake) = publisher(vec![], false);
        publisher.enqueue("a", false, never).unwrap();
        publisher.enqueue("b", false, never).unwrap();
        wait_for("a to run", || publisher.snapshot().1.is_some());
        publisher.shutdown(Duration::from_secs(5));
        assert!(publisher.snapshot().1.is_none());
        assert_eq!(*fake.log.lock().unwrap(), ["a"]);
        assert_eq!(done_of(&fake)["a"], ["publish_cancelled"]);
    }
}
