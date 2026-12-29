//! Photo books: the commands of the page. A book is made in the background,
//! one at a time (see [`book_job`]), with its progress as `books:progress`;
//! `books:changed` says that the list may have changed.
//!
//! A book belongs to the account it was made in. Every command and every
//! address of the `book` scheme looks for it there; to another account it does
//! not exist. Only one whose state cannot be read is everybody's, to delete it.

pub mod commands;
mod edit;
mod forms;
mod pdf;
#[cfg(test)]
pub(crate) mod tests;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_book::{Book, Order, Progress, Source, Store, StoreError, map_place};
use core_storage::Scope;
use ollama_model::Ollama;
use picture_tools::Format;
use serde::Serialize;
use uuid::Uuid;

use self::forms::{
    BookEntry, BooksOverview, MostChars, OpenBook, Size, day_forms, open_parts, photo_forms,
    wanted_maps,
};
use crate::book_job;
use crate::book_models::ModelSettings;
use crate::book_pages::Pages;
use crate::error::{CommandError, CommandResult};

const SETTINGS: &str = "settings.json";
const MOST_MAP_BYTES: usize = 20_000_000;
/// So long after a text written anew the photos leave the model alone. Often
/// another text follows, and it would wait for the graphics card to change the
/// models: 13 to 41 s instead of 2 to 4.
const REST_AFTER_TEXT: Duration = Duration::from_secs(120);

/// Managed state: the stored books and the one that is being made.
pub struct Books {
    store: Store,
    data_dir: PathBuf,
    running: Mutex<Option<Running>>,
    /// Whether a model writes a single text anew, see [`Books::alone`].
    rewriting: AtomicBool,
    /// When the last of them was written or given up.
    written: Mutex<Option<Instant>>,
    rest: Duration,
    pages: Pages,
}

struct Running {
    owner: Option<Uuid>,
    stop: Arc<AtomicBool>,
    progress: RunningBook,
}

/// How far the book is that is being made.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunningBook {
    book: Uuid,
    stage: &'static str,
    done: usize,
    /// 0: not known yet.
    total: usize,
}

/// A book that counts as being made until [`Books::end`].
#[derive(Debug)]
pub struct Started {
    pub book: Uuid,
    pub owner: Option<Uuid>,
    pub stop: Arc<AtomicBool>,
}

/// While it lives, no other text is written anew.
pub(crate) struct Alone<'a>(&'a Books);

impl Drop for Alone<'_> {
    fn drop(&mut self) {
        // The rest begins first, so that nobody finds the model free in between.
        *self.0.written() = Some(Instant::now());
        self.0.rewriting.store(false, Ordering::SeqCst);
    }
}

/// Whose books the page may see. An error while nobody is signed in.
pub fn owner_of(scope: Scope) -> CommandResult<Option<Uuid>> {
    match scope {
        Scope::Unowned => Ok(None),
        Scope::Owner(user) => Ok(Some(user)),
        Scope::Nobody => Err(CommandError::new("not_signed_in", "nobody is signed in")),
    }
}

fn busy() -> CommandError {
    CommandError::new("book_busy", "a book is being made")
}

fn not_found() -> CommandError {
    StoreError::Gone.into()
}

impl Books {
    pub fn new(data_dir: &Path) -> Books {
        Books {
            store: Store::at(data_dir),
            data_dir: data_dir.to_owned(),
            running: Mutex::default(),
            rewriting: AtomicBool::default(),
            written: Mutex::default(),
            rest: REST_AFTER_TEXT,
            pages: Pages::default(),
        }
    }

    /// Another rest after a text, for tests and self-tests.
    pub(crate) fn rest_after_text(&mut self, rest: Duration) {
        self.rest = rest;
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn pages(&self) -> &Pages {
        &self.pages
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn written(&self) -> MutexGuard<'_, Option<Instant>> {
        self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The right to have a text written anew; `None` while another one is.
    pub(crate) fn alone(&self) -> Option<Alone<'_>> {
        let was = self.rewriting.swap(true, Ordering::SeqCst);
        // Not `then_some`: an `Alone` made for nothing would end the other one.
        (!was).then(|| Alone(self))
    }

    /// Whether the photos have to leave the model alone: a book is being made or
    /// a text written, whosever it is, or one was written a short while ago.
    pub fn is_busy(&self) -> bool {
        self.running().is_some() || self.rewriting.load(Ordering::SeqCst) || self.rests()
    }

    fn rests(&self) -> bool {
        self.written().is_some_and(|at| at.elapsed() < self.rest)
    }

    /// The tours of a book that is finished; none of any other.
    fn tours_of_finished(&self, book: Uuid) -> Vec<Uuid> {
        let state = self.store.state(book).ok();
        let finished = state.filter(|state| state.stage == Progress::Finished);
        finished.map_or_else(Vec::new, |state| state.order.tours)
    }

    /// Stops the book that is being made, whosever it is; does not wait.
    pub fn stop(&self) {
        if let Some(running) = self.running().as_ref() {
            running.stop.store(true, Ordering::SeqCst);
        }
    }

    /// The books made without an account become those of the open one.
    pub fn claim(&self, scope: Scope) {
        if let Scope::Owner(user) = scope
            && let Err(e) = self.store.claim(user)
        {
            // Tried again at the next start.
            eprintln!("error: books without an account stay without one: {e}");
        }
    }

    /// Deletes the books of an account that was removed from this device.
    pub fn forget(&self, user: Uuid) -> CommandResult<()> {
        let deleted = self.store.delete_of(user);
        deleted
            .map(drop)
            .map_err(|e| CommandError::new("books_left", e.to_string()))
    }

    /// Stores a new book, which is being made from now on.
    fn begin(&self, scope: Scope, order: Order) -> CommandResult<Started> {
        let owner = owner_of(scope)?;
        if order.tours.is_empty() {
            return Err(CommandError::new("book_empty", "there is no tour"));
        }
        let mut running = self.running();
        if running.is_some() {
            return Err(busy());
        }
        // Its tours are read later: that takes a while.
        let book = self.store.create(owner, order, &Source::default())?;
        Ok(start(&mut running, book, owner))
    }

    /// Goes on with a book that is not finished.
    pub fn begin_again(&self, scope: Scope, book: Uuid) -> CommandResult<Started> {
        let owner = owner_of(scope)?;
        if self.state(scope, book)?.stage == Progress::Finished {
            return Err(StoreError::Finished.into());
        }
        // One that is there already only needs to be noted as finished.
        match self.store.book(book) {
            Ok(_) | Err(StoreError::Gone) => {}
            Err(e) => return Err(e.into()),
        }
        let mut running = self.running();
        if running.is_some() {
            return Err(busy());
        }
        Ok(start(&mut running, book, owner))
    }

    /// The thread of the book is over.
    fn end(&self) {
        *self.running() = None;
    }

    fn cancel(&self, scope: Scope) -> CommandResult<()> {
        let owner = owner_of(scope)?;
        if let Some(running) = self.running().as_ref().filter(|r| r.owner == owner) {
            running.stop.store(true, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Notes how far the book is; returns that to be told.
    fn progress(&self, stage: &'static str, done: usize, total: usize) -> Option<RunningBook> {
        let mut running = self.running();
        let progress = &mut running.as_mut()?.progress;
        *progress = RunningBook {
            stage,
            done,
            total,
            ..*progress
        };
        Some(progress.clone())
    }

    fn overview(&self, scope: Scope) -> BooksOverview {
        let Ok(owner) = owner_of(scope) else {
            return BooksOverview {
                books: Vec::new(),
                running: None,
            };
        };
        let running = self
            .running()
            .as_ref()
            .filter(|r| r.owner == owner)
            .map(|r| r.progress.clone());
        let books = self.store.list(owner);
        BooksOverview {
            books: books.into_iter().map(BookEntry::from).collect(),
            running,
        }
    }

    /// How many books go with the open account.
    fn count(&self, scope: Scope) -> usize {
        let books = owner_of(scope).map(|owner| self.store.list(owner));
        let books = books.unwrap_or_default();
        books.iter().filter(|entry| entry.state.is_some()).count()
    }

    fn state(&self, scope: Scope, book: Uuid) -> CommandResult<core_book::State> {
        let owner = owner_of(scope)?;
        let state = self.store.state(book)?;
        match state.owner == owner {
            true => Ok(state),
            false => Err(not_found()),
        }
    }

    /// A finished book of the open account.
    pub fn book(&self, scope: Scope, book: Uuid) -> CommandResult<Book> {
        self.state(scope, book)?;
        Ok(self.store.book(book)?)
    }

    fn open(&self, scope: Scope, id: Uuid) -> CommandResult<OpenBook> {
        let entry = self.store.entry(id, owner_of(scope)?);
        let entry = entry.ok_or_else(not_found)?;
        // Tells also what is wrong with one that cannot be read.
        let state = self.store.state(id)?;
        let book = match self.store.book(id) {
            Err(StoreError::Gone) if entry.unread.is_some() => {
                return Err(StoreError::Damaged.into());
            }
            Err(StoreError::Gone) => None,
            book => Some(book?),
        };
        let (width, height) = map_place();
        let of_book = book.as_ref();
        Ok(OpenBook {
            order: state.order.into(),
            remarks: state.remarks,
            map_place: Size { width, height },
            parts: of_book.map(open_parts).unwrap_or_default(),
            maps: of_book.map(wanted_maps).unwrap_or_default(),
            title: of_book.map(|b| (&b.title).into()).unwrap_or_default(),
            cover: of_book.map(|b| (&b.cover).into()).unwrap_or_default(),
            photos: of_book.map(photo_forms).unwrap_or_default(),
            days: of_book.map(day_forms).unwrap_or_default(),
            most: MostChars::ALLOWED,
            entry: entry.into(),
        })
    }

    /// Puts a map on the page of a way, or notes that there is none if `jpeg`
    /// is empty.
    fn set_map(
        &self,
        scope: Scope,
        id: Uuid,
        route: usize,
        credit: Option<String>,
        jpeg: &[u8],
    ) -> CommandResult<()> {
        let book = self.book(scope, id)?;
        if route >= book.routes.len() {
            return Err(not_found());
        }
        if jpeg.len() > MOST_MAP_BYTES {
            return Err(CommandError::new("map_too_large", "the map is too large"));
        }
        let folder = self.store.folder(id);
        let new = match jpeg {
            [] => None,
            _ if Format::from_head(jpeg) != Some(Format::Jpeg) => {
                return Err(CommandError::new("map_no_jpeg", "the map is no JPEG"));
            }
            _ => {
                // Another name each time: by it, the page is known as changed.
                let name = format!("map-{}.jpg", Uuid::now_v7());
                write_whole(&folder.join(&name), jpeg)
                    .map_err(|e| CommandError::from(StoreError::from(e)))?;
                Some(name)
            }
        };
        let changed = self.store.change(id, |book| {
            let route = book.routes.get_mut(route).ok_or(StoreError::Gone)?;
            route.map_tried = true;
            route.credit = new.is_some().then_some(credit).flatten();
            Ok(std::mem::replace(&mut route.map, new.clone()))
        });
        let unused = match &changed {
            Ok(old) => old.as_ref(),
            // It may have failed after the book was written.
            Err(_) => new.as_ref().filter(|new| {
                let book = self.store.book(id);
                book.is_ok_and(|b| b.routes.iter().all(|r| r.map.as_ref() != Some(*new)))
            }),
        };
        if let Some(name) = unused.filter(|name| is_plain(name)) {
            let _ = std::fs::remove_file(folder.join(name));
        }
        changed?;
        Ok(())
    }

    fn delete(&self, scope: Scope, id: Uuid) -> CommandResult<()> {
        // Finds also one whose state cannot be read.
        let entry = self.store.entry(id, owner_of(scope)?);
        entry.ok_or_else(not_found)?;
        let is_it = |running: &Running| running.progress.book == id;
        if self.running().as_ref().is_some_and(is_it) {
            return Err(busy());
        }
        Ok(self.store.delete(id)?)
    }

    fn settings_file(&self) -> PathBuf {
        self.data_dir.join("books").join(SETTINGS)
    }

    /// The defaults if there are none, or none that can be read.
    pub fn settings(&self) -> ModelSettings {
        let json = std::fs::read(self.settings_file()).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    /// Stores nothing if the address is not one of this computer.
    pub fn set_settings(&self, settings: &ModelSettings) -> CommandResult<()> {
        Ollama::at(settings.address())
            .map_err(|_| CommandError::new("not_here", "not an address of this computer"))?;
        let failed = |e: io::Error| CommandError::io(SETTINGS, &e);
        let file = self.settings_file();
        std::fs::create_dir_all(self.data_dir.join("books")).map_err(failed)?;
        let json = serde_json::to_vec_pretty(settings).map_err(|e| failed(e.into()))?;
        write_whole(&file, &json).map_err(failed)
    }
}

fn start(running: &mut Option<Running>, book: Uuid, owner: Option<Uuid>) -> Started {
    let stop = Arc::new(AtomicBool::new(false));
    *running = Some(Running {
        owner,
        stop: Arc::clone(&stop),
        progress: RunningBook {
            book,
            stage: book_job::PHOTOS_STAGE,
            done: 0,
            total: 0,
        },
    });
    Started { book, owner, stop }
}

/// Whether it names a file in the folder itself.
fn is_plain(name: &str) -> bool {
    Path::new(name).file_name().is_some_and(|file| file == name)
}

/// Writes the whole file or leaves the old one. The ending is that of the
/// leftovers the store clears away.
pub(crate) fn write_whole(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = target.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::Builder::new()
        .suffix(".part")
        .tempfile_in(folder)
        .map_err(without_path)?;
    file.write_all(bytes).map_err(without_path)?;
    file.as_file().sync_all()?;
    file.persist(target).map(drop).map_err(|e| e.error)
}

/// The errors of `tempfile` name the whole path; what is left says why. Those of
/// the system itself name none.
fn without_path(e: io::Error) -> io::Error {
    match e.raw_os_error() {
        Some(_) => e,
        None => e.kind().into(),
    }
}
