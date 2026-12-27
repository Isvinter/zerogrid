//! Photo books: the commands of the page. A book is made in the background,
//! one at a time (see [`book_job`]), with its progress as `books:progress`;
//! `books:changed` says that the list may have changed.
//!
//! A book belongs to the account it was made in. Every command and every
//! address of the `book` scheme looks for it there; to another account it does
//! not exist. Only one whose state cannot be read is everybody's, to delete it.

use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_app::App;
use core_book::{
    Amount, Book, Entry, Order, Problem, Progress, Purpose, Source, Spot, Spread, Store,
    StoreError, Unread, Why, forget_photos, from_tours, map_place, part_key, spots_of_part, texts,
    too_coarse, typeset,
};
use core_storage::Scope;
use ollama_model::Ollama;
use percent_encoding::percent_decode_str;
use picture_tools::Format;
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::account::Accounts;
use crate::book_job::{self, Work};
use crate::book_models::{ModelSettings, ModelState};
use crate::book_pages::{Pages, parts};
use crate::build::blocking;
use crate::error::{CommandError, CommandResult};
use crate::whisper;

const CHANGED_EVENT: &str = "books:changed";
const PROGRESS_EVENT: &str = "books:progress";
const SETTINGS: &str = "settings.json";
const MOST_MAP_BYTES: usize = 20_000_000;

/// Managed state: the stored books and the one that is being made.
pub struct Books {
    store: Store,
    data_dir: PathBuf,
    running: Mutex<Option<Running>>,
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

/// An [`Order`] as the page has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderForm {
    tours: Vec<Uuid>,
    other_days: bool,
    amount: AmountForm,
    title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AmountForm {
    Short,
    Normal,
    Many,
}

impl From<OrderForm> for Order {
    fn from(form: OrderForm) -> Order {
        let title = form.title.map(|title| title.trim().to_owned());
        Order {
            tours: form.tours,
            other_days: form.other_days,
            amount: match form.amount {
                AmountForm::Short => Amount::Short,
                AmountForm::Normal => Amount::Normal,
                AmountForm::Many => Amount::Many,
            },
            title: title.filter(|title| !title.is_empty()),
        }
    }
}

impl From<Order> for OrderForm {
    fn from(order: Order) -> OrderForm {
        OrderForm {
            tours: order.tours,
            other_days: order.other_days,
            amount: match order.amount {
                Amount::Short => AmountForm::Short,
                Amount::Normal => AmountForm::Normal,
                Amount::Many => AmountForm::Many,
            },
            title: order.title,
        }
    }
}

/// A book in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BookEntry {
    id: Uuid,
    title: String,
    period: String,
    pages: usize,
    /// The key of the picture of its cover.
    cover: Option<String>,
    /// `finished`, or why it is not: `stopped`, `model_gone`, `failed`.
    /// `None`: nobody knows, and it can only be deleted.
    stage: Option<&'static str>,
    created_ms: Option<i64>,
    /// Why it cannot be read, if so: `damaged` or `newer`.
    unread: Option<&'static str>,
}

impl From<Entry> for BookEntry {
    fn from(entry: Entry) -> BookEntry {
        BookEntry {
            id: entry.id,
            title: entry.title,
            period: entry.period,
            pages: entry.pages,
            cover: entry.cover,
            stage: entry.state.as_ref().map(|state| match state.stage {
                Progress::Finished => "finished",
                Progress::Unfinished(Why::Stopped) => "stopped",
                Progress::Unfinished(Why::ModelGone) => "model_gone",
                Progress::Unfinished(Why::Failed) => "failed",
            }),
            created_ms: entry.state.map(|state| state.created_ms),
            unread: entry.unread.map(|why| match why {
                Unread::Damaged => "damaged",
                Unread::Newer => "newer",
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BooksOverview {
    books: Vec<BookEntry>,
    running: Option<RunningBook>,
}

#[derive(Debug, Serialize)]
pub struct OpenBook {
    entry: BookEntry,
    order: OrderForm,
    remarks: Vec<String>,
    map_place: Size,
    /// None if the book is not finished.
    parts: Vec<OpenPart>,
    maps: Vec<WantedMap>,
}

/// In millimetres.
#[derive(Debug, PartialEq, Serialize)]
struct Size {
    width: f32,
    height: f32,
}

#[derive(Debug, PartialEq, Serialize)]
struct OpenPart {
    key: String,
    left_out: bool,
    spots: Vec<OpenSpot>,
}

/// In millimetres from the upper left corner of the part.
#[derive(Debug, PartialEq, Serialize)]
struct OpenSpot {
    #[serde(flatten)]
    what: SpotForm,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SpotForm {
    Photo { photo: Uuid },
    Caption { photo: Uuid },
    DayText { day: usize },
    Quote { day: usize },
    Second { day: usize },
    Title,
    Cover { photo: Uuid },
}

impl From<Spot> for SpotForm {
    fn from(spot: Spot) -> SpotForm {
        match spot {
            Spot::Photo(photo) => SpotForm::Photo { photo },
            Spot::Caption(photo) => SpotForm::Caption { photo },
            Spot::DayText(day) => SpotForm::DayText { day },
            Spot::Quote(day) => SpotForm::Quote { day },
            Spot::Second(day) => SpotForm::Second { day },
            Spot::Title => SpotForm::Title,
            Spot::Cover(photo) => SpotForm::Cover { photo },
        }
    }
}

/// A way no map was drawn for yet.
#[derive(Debug, PartialEq, Serialize)]
struct WantedMap {
    route: usize,
    /// Longitude and latitude, section by section.
    line: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SavedPdf {
    pages: usize,
    /// Photos too coarse for print: the name of the day, and the dpi.
    coarse: Vec<(String, u32)>,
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
            pages: Pages::default(),
        }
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

    fn save_pdf(&self, scope: Scope, id: Uuid, print: bool, to: &Path) -> CommandResult<SavedPdf> {
        let book = self.book(scope, id)?;
        // Before the pages are set, which takes a while.
        let target = Target::of(to, &self.data_dir)?;
        let purpose = match print {
            true => Purpose::Print,
            false => Purpose::Screen,
        };
        let set = typeset(&book, &self.store.folder(id), purpose);
        // The pages go with the closure, else their photos would stay.
        let made = set.and_then(|set| Ok((set.pages(), set.pdf()?)));
        // Also after a failure.
        forget_photos();
        let (pages, pdf) = made?;
        target.write(&pdf)?;
        Ok(SavedPdf {
            pages,
            coarse: too_coarse(&book),
        })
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

fn open_parts(book: &Book) -> Vec<OpenPart> {
    let open = |part| OpenPart {
        key: part_key(book, part),
        left_out: match part {
            core_book::Part::Spread(i) => book.spreads.get(i).is_some_and(|s| s.left_out()),
            _ => false,
        },
        spots: spots_of_part(book, part)
            .into_iter()
            .map(|(spot, place)| OpenSpot {
                what: spot.into(),
                x: place.x,
                y: place.y,
                w: place.w,
                h: place.h,
            })
            .collect(),
    };
    parts(book).into_iter().map(open).collect()
}

/// None for the tours of the table: they are lines beside it.
fn wanted_maps(book: &Book) -> Vec<WantedMap> {
    let in_table = |route: usize| {
        let mut spreads = book.spreads.iter();
        spreads.any(|s| matches!(s, Spread::Tours { routes, .. } if routes.contains(&route)))
    };
    let routes = book.routes.iter().enumerate();
    routes
        .filter(|(_, route)| route.map.is_none() && !route.map_tried)
        .filter(|(i, _)| !in_table(*i))
        .map(|(i, route)| WantedMap {
            route: i,
            line: route.line.clone(),
        })
        .collect()
}

/// Whether it names a file in the folder itself.
fn is_plain(name: &str) -> bool {
    Path::new(name).file_name().is_some_and(|file| file == name)
}

/// Writes the whole file or leaves the old one. The ending is that of the
/// leftovers the store clears away.
fn write_whole(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = target.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::Builder::new()
        .suffix(".part")
        .tempfile_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(target).map(drop).map_err(|e| e.error)
}

/// Where a PDF goes.
#[derive(Debug)]
struct Target {
    pdf: PathBuf,
    folder: PathBuf,
    /// Whether the user agreed to replace the file: the dialog asked for the
    /// name they gave, not for the one with the ending added here.
    replace: bool,
}

impl Target {
    fn of(path: &Path, data_dir: &Path) -> CommandResult<Target> {
        let is_pdf = path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("pdf"));
        let no_file = || CommandError::new("io", "there is no name for the file");
        let mut name = path.file_name().ok_or_else(no_file)?.to_owned();
        if !is_pdf {
            name.push(".pdf");
        }
        let pdf = path.with_file_name(name);
        let folder = match pdf.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder.to_owned(),
            _ => PathBuf::from("."),
        };
        let real = |folder: &Path| {
            folder
                .canonicalize()
                .map_err(|e| CommandError::io("the folder", &e))
        };
        if real(&folder)?.starts_with(real(data_dir)?) {
            return Err(CommandError::new(
                "in_data_folder",
                "this folder belongs to Base",
            ));
        }
        if !is_pdf && pdf.symlink_metadata().is_ok() {
            return Err(exists());
        }
        Ok(Target {
            pdf,
            folder,
            replace: is_pdf,
        })
    }

    fn write(&self, bytes: &[u8]) -> CommandResult<()> {
        let failed = |e: io::Error| CommandError::io("the PDF", &e);
        let mut file = tempfile::Builder::new()
            .prefix(".buch-")
            // As for any new file: the umask takes away what it does not allow.
            .permissions(std::fs::Permissions::from_mode(0o666))
            .tempfile_in(&self.folder)
            .map_err(failed)?;
        file.write_all(bytes).map_err(failed)?;
        file.as_file().sync_all().map_err(failed)?;
        let written = match self.replace {
            true => file.persist(&self.pdf),
            false => file.persist_noclobber(&self.pdf),
        };
        written.map(drop).map_err(|e| match e.error.kind() {
            io::ErrorKind::AlreadyExists => exists(),
            _ => failed(e.error),
        })
    }
}

fn exists() -> CommandError {
    CommandError::new("exists", "there is such a file already")
}

/// What a book of some tours would be made of.
#[derive(Debug, PartialEq, Serialize)]
pub struct BookCheck {
    /// Without those of other days.
    photos: usize,
    other_days: usize,
    notes: usize,
    /// Voice notes without a text.
    untranscribed: usize,
    speech_ready: bool,
    title: String,
    models: ModelState,
}

fn check(app: &App, tours: &[Uuid], settings: &ModelSettings) -> CommandResult<BookCheck> {
    let source = from_tours(app, tours, false, &book_job::offset_min)?;
    let mut check = BookCheck {
        photos: source.photos.len(),
        other_days: 0,
        notes: source.notes.len(),
        untranscribed: 0,
        speech_ready: whisper::config(app)?.is_ready(),
        title: texts::title(&source),
        models: ModelState::now(settings),
    };
    for problem in &source.problems {
        match problem {
            Problem::OtherDays(n) => check.other_days = *n,
            Problem::NoTranscript(n) => check.untranscribed = *n,
            _ => {}
        }
    }
    Ok(check)
}

fn changed(handle: &AppHandle) {
    if let Err(e) = handle.emit(CHANGED_EVENT, ()) {
        eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
    }
}

/// Ends a run, also when it panics.
struct End(AppHandle);

impl Drop for End {
    fn drop(&mut self) {
        self.0.state::<Books>().end();
        changed(&self.0);
    }
}

fn make_in_background(handle: &AppHandle, started: Started, plain: bool) {
    let handle = handle.clone();
    changed(&handle);
    tauri::async_runtime::spawn_blocking(move || {
        let _end = End(handle.clone());
        let books = handle.state::<Books>();
        let app = handle.state::<App>();
        let accounts = handle.state::<Accounts>();
        let is_open = || owner_of(accounts.scope()).is_ok_and(|owner| owner == started.owner);
        let settings = (!plain).then(|| books.settings());
        book_job::run(&Work {
            app: &app,
            store: books.store(),
            book: started.book,
            stop: &started.stop,
            transcribe: &|tour, note| {
                let _job = accounts.job();
                if !is_open() {
                    return Err(not_found());
                }
                whisper::transcribe_if_empty(&app, tour, note, &whisper::config(&app)?)
            },
            models: settings.as_ref(),
            tell: &|stage, done, total| {
                let progress = books.progress(stage, done, total);
                if let Some(progress) = progress.filter(|_| is_open())
                    && let Err(e) = handle.emit(PROGRESS_EVENT, progress)
                {
                    eprintln!("error: cannot emit {PROGRESS_EVENT}: {e}");
                }
            },
        });
    });
}

/// Runs `operation` with the books and the scope of the page.
async fn with_books<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Books, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let scope = handle.state::<Accounts>().scope();
        operation(&handle.state::<Books>(), scope)
    })
    .await
}

/// Starts to make a book in the background. No other account can be opened
/// between the look at whose it is and the note that it is being made.
fn begin<T>(
    handle: &AppHandle,
    plain: bool,
    begin: impl FnOnce(&Books, Scope) -> CommandResult<Started>,
    result: impl FnOnce(&Started) -> T,
) -> CommandResult<T> {
    let accounts = handle.state::<Accounts>();
    let started = {
        let _job = accounts.job();
        begin(&handle.state::<Books>(), accounts.scope())?
    };
    let result = result(&started);
    make_in_background(handle, started, plain);
    Ok(result)
}

#[tauri::command]
pub async fn books_overview(handle: AppHandle) -> CommandResult<BooksOverview> {
    with_books(handle, |books, scope| Ok(books.overview(scope))).await
}

/// What a book of these tours would be made of, and by which models.
#[tauri::command]
pub async fn book_check(handle: AppHandle, tours: Vec<Uuid>) -> CommandResult<BookCheck> {
    blocking(handle, move |handle| {
        let settings = handle.state::<Books>().settings();
        check(&handle.state::<App>(), &tours, &settings)
    })
    .await
}

/// Returns at once; the book is made in the background. `plain`: without
/// models. `book_busy` while one is being made.
#[tauri::command]
pub async fn book_create(handle: AppHandle, order: OrderForm, plain: bool) -> CommandResult<Uuid> {
    blocking(handle, move |handle| {
        let order = order.into();
        begin(
            handle,
            plain,
            |books, scope| books.begin(scope, order),
            |s| s.book,
        )
    })
    .await
}

/// The book stops soon: a photo or a request to a model is finished first.
#[tauri::command]
pub async fn book_cancel(handle: AppHandle) -> CommandResult<()> {
    with_books(handle, |books, scope| books.cancel(scope)).await
}

#[tauri::command]
pub async fn book_resume(handle: AppHandle, id: Uuid, plain: bool) -> CommandResult<()> {
    blocking(handle, move |handle| {
        begin(
            handle,
            plain,
            |books, scope| books.begin_again(scope, id),
            |_| (),
        )
    })
    .await
}

/// A book with its pages; one that is not finished has none.
#[tauri::command]
pub async fn book_open(handle: AppHandle, id: Uuid) -> CommandResult<OpenBook> {
    with_books(handle, move |books, scope| books.open(scope, id)).await
}

/// The body is the JPEG of a map, empty if none can be drawn. Headers: `book`,
/// `route`, both as `book_open` gives them, and `credit`, percent-encoded.
#[tauri::command]
pub async fn book_set_map(handle: AppHandle, request: Request<'_>) -> CommandResult<()> {
    let wrong = |what: &str| CommandError::new("invalid", format!("{what} is missing or wrong"));
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let book = header("book").and_then(|v| v.parse().ok());
    let book: Uuid = book.ok_or_else(|| wrong("book"))?;
    let route = header("route").and_then(|v| v.parse().ok());
    let route: usize = route.ok_or_else(|| wrong("route"))?;
    let credit = header("credit").map(|v| percent_decode_str(v).decode_utf8_lossy().into_owned());
    let credit = credit.filter(|credit| !credit.trim().is_empty());
    let InvokeBody::Raw(jpeg) = request.body() else {
        return Err(wrong("the picture"));
    };
    let jpeg = jpeg.clone();
    with_books(handle, move |books, scope| {
        books.set_map(scope, book, route, credit, &jpeg)
    })
    .await
}

/// Saves the book at `path`, to look at or for a printer. `.pdf` is added if it
/// is missing; `exists` if there is a file of that name then.
#[tauri::command]
pub async fn book_pdf(
    handle: AppHandle,
    id: Uuid,
    print: bool,
    path: String,
) -> CommandResult<SavedPdf> {
    with_books(handle, move |books, scope| {
        books.save_pdf(scope, id, print, Path::new(&path))
    })
    .await
}

/// `book_busy` for the one that is being made: cancel it first.
#[tauri::command]
pub async fn book_delete(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    with_books(handle.clone(), move |books, scope| books.delete(scope, id)).await?;
    changed(&handle);
    Ok(())
}

/// How many books would go with the open account.
#[tauri::command]
pub async fn books_of_account(handle: AppHandle) -> CommandResult<usize> {
    with_books(handle, |books, scope| Ok(books.count(scope))).await
}

#[tauri::command]
pub async fn book_models(handle: AppHandle) -> CommandResult<ModelState> {
    with_books(handle, |books, _| Ok(ModelState::now(&books.settings()))).await
}

/// Replaces all three; what is `None` or blank is left to Base. `not_here` if
/// the address is not one of this computer; nothing is stored then.
#[tauri::command]
pub async fn book_set_models(
    handle: AppHandle,
    address: Option<String>,
    judge: Option<String>,
    writer: Option<String>,
) -> CommandResult<()> {
    let given = |text: Option<String>| {
        let text = text.map(|text| text.trim().to_owned());
        text.filter(|text| !text.is_empty())
    };
    let settings = ModelSettings {
        address: given(address),
        judge: given(judge),
        writer: given(writer),
    };
    with_books(handle, move |books, _| books.set_settings(&settings)).await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use core_app::{AppListener, MediaInput, MediaKind, MediaSource, RecordingStatus};
    use core_book::PHOTOS;
    use core_location::{Fix, SourceStatus};
    use serde_json::{Value, json};

    use super::*;
    use crate::account::tests::{ALEX, with_account};
    use crate::account::{Viewer, remove_account, switch_with_books};
    use crate::media::ffmpeg_available;
    use crate::media::tests::fixture;
    use crate::whisper::WhisperConfig;

    pub(crate) const KIM: Scope = Scope::Owner(Uuid::from_u128(0xb2));
    const PASSWORD: &str = "correct horse battery";
    const NAME: &str = "Rund um den See";
    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk>
        <name>Rund um den See</name><type>hiking</type><trkseg>
        <trkpt lat="10.0" lon="20.0"><ele>500</ele><time>2027-01-15T08:00:00Z</time></trkpt>
        <trkpt lat="10.02" lon="20.0"><ele>600</ele><time>2027-01-15T09:00:00Z</time></trkpt>
        </trkseg></trk></gpx>"#;

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    /// Base without a window: a tour with two photos.
    pub(crate) struct Place {
        /// Kept for as long as the test runs.
        _temp: Option<tempfile::TempDir>,
        pub dir: PathBuf,
        pub app: App,
        pub books: Books,
        pub tour: Uuid,
    }

    /// How a run goes.
    pub(crate) struct How<'a> {
        pub models: Option<&'a ModelSettings>,
        pub speech: Option<PathBuf>,
        /// Hears each step, before the next.
        pub tell: &'a (dyn Fn(&Place, &'static str, usize, usize) + Sync),
    }

    pub(crate) const PLAIN: How = How {
        models: None,
        speech: None,
        tell: &|_, _, _, _| {},
    };

    impl Place {
        pub fn new() -> Place {
            let temp = tempfile::tempdir().unwrap();
            let dir = temp.path().to_owned();
            let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
            Place::of(app, dir, Some(temp))
        }

        /// With the account of ALEX open; whoever makes it removes its folder.
        fn signed_in(name: &str) -> (Place, Accounts) {
            let (app, dir) = with_account(name, PASSWORD);
            app.unlock(ALEX, PASSWORD).unwrap();
            let viewer = Arc::new(Viewer::new());
            viewer.refresh(&app);
            (Place::of(app, dir, None), Accounts::new(viewer))
        }

        fn of(app: App, dir: PathBuf, temp: Option<tempfile::TempDir>) -> Place {
            let tour = app.import_gpx(GPX, None).unwrap()[0].id;
            for name in ["a.jpg", "b.jpg"] {
                app.add_photo_file(tour, &fixture(name), 0).unwrap();
            }
            Place {
                books: Books::new(&dir),
                _temp: temp,
                dir,
                app,
                tour,
            }
        }

        pub fn order(&self) -> Order {
            Order {
                tours: vec![self.tour],
                other_days: true,
                amount: Amount::Normal,
                title: None,
            }
        }

        pub fn begin(&self, scope: Scope) -> Started {
            self.books.begin(scope, self.order()).unwrap()
        }

        /// As the thread of a book does it.
        pub fn run(&self, started: &Started, how: &How) {
            let config = WhisperConfig {
                program: how.speech.clone(),
                model: self.dir.join("model.bin"),
                language: "de".into(),
            };
            std::fs::write(&config.model, b"").unwrap();
            book_job::run(&Work {
                app: &self.app,
                store: &self.books.store,
                book: started.book,
                stop: &started.stop,
                transcribe: &|tour, note| {
                    whisper::transcribe_if_empty(&self.app, tour, note, &config)
                },
                models: how.models,
                tell: &|stage, done, total| {
                    self.books.progress(stage, done, total);
                    (how.tell)(self, stage, done, total);
                },
            });
            self.books.end();
        }

        pub fn made(&self, scope: Scope) -> Uuid {
            let started = self.begin(scope);
            self.run(&started, &PLAIN);
            assert_eq!(self.stage(started.book), Progress::Finished);
            started.book
        }

        pub fn stage(&self, book: Uuid) -> Progress {
            self.books.store.state(book).unwrap().stage
        }

        pub fn remarks(&self, book: Uuid) -> Vec<String> {
            self.books.store.state(book).unwrap().remarks
        }

        pub fn add_voice(&self) -> Uuid {
            let file = format!("media/{}.m4a", Uuid::now_v7());
            std::fs::copy(fixture("voice.m4a"), self.dir.join(&file)).unwrap();
            let voice = MediaInput {
                kind: MediaKind::Voice,
                source: MediaSource::Spoken,
                file: Some(file),
                text: None,
                time_ms: None,
                lat: None,
                lon: None,
            };
            let added = self.app.add_track_media(self.tour, None, voice);
            added.unwrap().record.id
        }

        fn listed(&self, scope: Scope) -> Vec<Uuid> {
            let overview = self.books.overview(scope);
            overview.books.iter().map(|book| book.id).collect()
        }
    }

    fn json_of(value: impl Serialize) -> Value {
        serde_json::to_value(value).unwrap()
    }

    fn code<T: std::fmt::Debug>(result: CommandResult<T>) -> &'static str {
        result.unwrap_err().code
    }

    #[test]
    fn only_one_book_at_a_time() {
        let place = Place::new();
        let first = place.begin(Scope::Unowned);
        assert_eq!(
            code(place.books.begin(Scope::Unowned, place.order())),
            "book_busy"
        );
        // No folder is left of the refused one.
        assert_eq!(place.listed(Scope::Unowned), [first.book]);
        assert_eq!(
            code(place.books.begin_again(Scope::Unowned, first.book)),
            "book_busy"
        );
        assert_eq!(
            code(place.books.delete(Scope::Unowned, first.book)),
            "book_busy"
        );
        place.books.end();
        place.begin(Scope::Unowned);
        place.books.delete(Scope::Unowned, first.book).unwrap();
        assert_eq!(place.listed(Scope::Unowned).len(), 1);
    }

    #[test]
    fn only_its_owner_hears_of_the_book_that_is_made() {
        let place = Place::new();
        let started = place.begin(Scope::Owner(ALEX));
        place.books.progress("judge", 3, 24);
        assert_eq!(
            json_of(place.books.overview(Scope::Owner(ALEX)).running),
            json!({"book": started.book, "stage": "judge", "done": 3, "total": 24})
        );
        for scope in [KIM, Scope::Unowned, Scope::Nobody] {
            assert_eq!(place.books.overview(scope).running, None);
            assert!(place.listed(scope).is_empty());
            let _ = place.books.cancel(scope);
        }
        assert!(!started.stop.load(Ordering::SeqCst));
        assert_eq!(code(place.books.begin(KIM, place.order())), "book_busy");
        place.books.cancel(Scope::Owner(ALEX)).unwrap();
        assert!(started.stop.load(Ordering::SeqCst));
    }

    #[test]
    fn with_nobody_signed_in_there_is_nothing() {
        let place = Place::new();
        let id = place.begin(Scope::Unowned).book;
        place.books.end();
        let books = &place.books;
        assert_eq!(books.count(Scope::Unowned), 1);
        assert_eq!(books.count(Scope::Nobody), 0);
        let nobody = Scope::Nobody;
        assert_eq!(code(books.begin(nobody, place.order())), "not_signed_in");
        assert_eq!(code(books.open(nobody, id)), "not_signed_in");
        assert_eq!(code(books.delete(nobody, id)), "not_signed_in");
        // Another account learns nothing of it.
        assert_eq!(code(books.open(KIM, id)), "not_found");
        assert_eq!(code(books.begin_again(KIM, id)), "not_found");
        assert_eq!(code(books.set_map(KIM, id, 0, None, b"")), "not_found");
        assert_eq!(
            code(books.save_pdf(KIM, id, false, Path::new("/x.pdf"))),
            "not_found"
        );
        assert_eq!(code(books.delete(KIM, id)), "not_found");
    }

    #[test]
    fn a_change_of_the_account_stops_the_book() {
        if !ffmpeg_available() {
            return;
        }
        let (place, accounts) = Place::signed_in("books-lock");
        let mine = accounts.scope();
        let started = place.begin(mine);
        let lock = |place: &Place, stage: &str, done: usize, _| {
            // Just before the tours are read, which are not there any more then.
            if (stage, done) == ("photos", 0) {
                let wait = Duration::from_secs(1);
                let (locked, changed) =
                    switch_with_books(&accounts, &place.app, &place.books, wait, App::lock);
                assert!(locked.is_ok() && changed);
            }
        };
        place.run(
            &started,
            &How {
                tell: &lock,
                ..PLAIN
            },
        );
        assert_eq!(
            place.stage(started.book),
            Progress::Unfinished(Why::Stopped)
        );
        assert_eq!(accounts.scope(), Scope::Nobody);
        assert!(place.remarks(started.book).is_empty());
        assert!(place.listed(accounts.scope()).is_empty() && place.listed(KIM).is_empty());
        // Back again, it goes on.
        let unlock = |app: &App| app.unlock(ALEX, PASSWORD);
        let wait = Duration::from_secs(1);
        switch_with_books(&accounts, &place.app, &place.books, wait, unlock)
            .0
            .unwrap();
        let again = place.books.begin_again(mine, started.book).unwrap();
        place.run(&again, &PLAIN);
        assert_eq!(place.stage(started.book), Progress::Finished);
        std::fs::remove_dir_all(&place.dir).unwrap();
    }

    #[test]
    fn signing_in_takes_the_books_without_an_account_over() {
        let (place, _) = Place::signed_in("books-claim");
        let book = place.begin(Scope::Unowned).book;
        place.books.end();
        place.app.lock().unwrap();
        let viewer = Arc::new(Viewer::new());
        viewer.refresh(&place.app);
        let accounts = Accounts::new(viewer);
        let unlock = |app: &App| app.unlock(ALEX, PASSWORD);
        let wait = Duration::from_secs(1);
        switch_with_books(&accounts, &place.app, &place.books, wait, unlock)
            .0
            .unwrap();
        assert_eq!(place.listed(Scope::Owner(ALEX)), [book]);
        assert!(place.listed(Scope::Unowned).is_empty());
        std::fs::remove_dir_all(&place.dir).unwrap();
    }

    #[test]
    fn removing_the_account_removes_its_books() {
        let (place, accounts) = Place::signed_in("books-remove");
        let mine = place.begin(accounts.scope());
        let folder = place.books.store.folder(mine.book);
        place.books.end();
        let other = place.begin(KIM).book;
        place.books.end();
        let running = place.books.begin_again(accounts.scope(), mine.book);
        let remove = |password: &str| {
            let wait = Duration::from_secs(1);
            let remove = |app: &App| remove_account(app, password);
            let user = switch_with_books(&accounts, &place.app, &place.books, wait, remove).0?;
            place.books.forget(user)
        };
        assert_eq!(code(remove("wrong horse battery")), "wrong_password");
        assert!(folder.exists());
        remove(PASSWORD).unwrap();
        assert!(!folder.exists());
        assert!(place.books.store.folder(other).exists());
        // The run goes on for a moment, and brings nothing back.
        let running = running.unwrap();
        running.stop.store(false, Ordering::SeqCst);
        place.run(&running, &PLAIN);
        assert!(!folder.exists());

        // Should that fail, it is told, as nobody could see them any more.
        let books = place.dir.join("books");
        std::fs::remove_dir_all(&books).unwrap();
        std::fs::write(&books, b"x").unwrap();
        assert_eq!(code(place.books.forget(ALEX)), "books_left");
        std::fs::remove_dir_all(&place.dir).unwrap();
    }

    #[test]
    fn deleting_the_tour_keeps_the_book() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        crate::media::delete_tour(&place.app, place.tour).unwrap();
        assert!(place.books.store.book(id).is_ok());
        let pdf = tempfile::tempdir().unwrap();
        let saved = place
            .books
            .save_pdf(Scope::Unowned, id, true, &pdf.path().join("buch.pdf"));
        assert_eq!(saved.unwrap().pages % 2, 0);
    }

    #[test]
    fn an_open_book_tells_all_the_page_needs() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let book = place.books.store.book(id).unwrap();
        let open = json_of(place.books.open(Scope::Unowned, id).unwrap());
        let entry = &open["entry"];
        assert_eq!(entry["title"], NAME);
        assert_eq!(entry["id"], json!(id));
        assert_eq!(
            (&entry["stage"], &entry["unread"]),
            (&json!("finished"), &Value::Null)
        );
        assert_eq!(entry["pages"], 2 + 2 * book.spreads.len());
        assert_eq!(
            open["order"],
            json!({"tours": [place.tour], "other_days": true, "amount": "normal", "title": null})
        );
        assert_eq!(open["map_place"], json!({"width": 250.0, "height": 146.0}));
        let parts = open["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2 + book.spreads.len());
        assert_eq!(parts[0]["key"], entry["cover"]);
        assert_eq!(parts[0]["left_out"], false);
        let kinds = |part: &Value| -> Vec<Value> {
            let spots = part["spots"].as_array().unwrap();
            spots.iter().map(|spot| spot["kind"].clone()).collect()
        };
        assert_eq!(kinds(&parts[0]), ["title", "cover"]);
        assert!(kinds(&parts[1]).contains(&json!("day_text")));
        assert!(parts[0]["spots"][1]["photo"].is_string());
        assert!(parts[0]["spots"][1]["w"].as_f64().unwrap() > 50.0);
        assert!(kinds(parts.last().unwrap()).is_empty());
        let maps = &open["maps"];
        assert_eq!(maps[0]["route"], 0);
        assert_eq!(maps[0]["line"][0][0], json!([20.0, 10.0]));
    }

    #[test]
    fn a_book_that_is_not_finished_has_no_pages() {
        let place = Place::new();
        let id = place.begin(Scope::Unowned).book;
        place.books.end();
        let open = json_of(place.books.open(Scope::Unowned, id).unwrap());
        assert_eq!(open["entry"]["stage"], "stopped");
        assert_eq!((&open["parts"], &open["maps"]), (&json!([]), &json!([])));
        assert_eq!(
            code(place.books.book(Scope::Unowned, id).map(drop)),
            "not_found"
        );
    }

    #[test]
    fn a_book_of_a_newer_base_says_so() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let books = &place.books;
        for file in ["book.json", "state.json"] {
            let newer = json!({"version": 99}).to_string();
            std::fs::write(books.store.folder(id).join(file), newer).unwrap();
            let entry = &json_of(books.overview(Scope::Unowned))["books"][0];
            assert_eq!(entry["unread"], "newer", "{file}");
            assert_eq!(code(books.open(Scope::Unowned, id)), "book_newer");
        }
        books.delete(Scope::Unowned, id).unwrap();
        assert!(place.listed(Scope::Unowned).is_empty());
    }

    #[test]
    fn a_book_nobody_can_read_can_only_be_deleted() {
        let place = Place::new();
        let id = place.begin(Scope::Owner(ALEX)).book;
        place.books.end();
        let state = place.books.store.folder(id).join("state.json");
        std::fs::write(state, "{").unwrap();
        let books = &place.books;
        let listed = json_of(books.overview(KIM));
        assert_eq!(listed["books"][0]["stage"], Value::Null);
        assert_eq!(listed["books"][0]["unread"], "damaged");
        // It is not known whose it is, so it goes with nobody.
        assert_eq!(books.count(KIM), 0);
        assert_eq!(code(books.open(KIM, id)), "book_damaged");
        assert_eq!(code(books.begin_again(KIM, id)), "book_damaged");
        assert_eq!(code(books.delete(Scope::Nobody, id)), "not_signed_in");
        books.delete(KIM, id).unwrap();
        assert!(place.listed(KIM).is_empty());
    }

    #[test]
    fn a_map_is_kept_and_replaced() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let books = &place.books;
        let set = |route, jpeg: &[u8]| {
            books.set_map(Scope::Unowned, id, route, Some("© Karte".into()), jpeg)
        };
        let route = || books.store.book(id).unwrap().routes.remove(0);
        let wanted = || books.open(Scope::Unowned, id).unwrap().maps.len();
        let files = || {
            let folder = std::fs::read_dir(books.store.folder(id)).unwrap();
            let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
            names.filter(|n| n.starts_with("map-")).collect::<Vec<_>>()
        };
        let jpeg = std::fs::read(fixture("a.jpg")).unwrap();
        let huge = [&jpeg[..], &vec![0; MOST_MAP_BYTES]].concat();
        assert_eq!(code(set(0, b"no picture")), "map_no_jpeg");
        assert_eq!(code(set(0, &huge)), "map_too_large");
        assert_eq!(code(set(7, &jpeg)), "not_found");
        assert!(!route().map_tried && files().is_empty());
        assert_eq!(wanted(), 1);

        set(0, &jpeg).unwrap();
        let first = route();
        assert_eq!(first.credit.as_deref(), Some("© Karte"));
        assert_eq!(files(), [first.map.clone().unwrap()]);
        assert_eq!(wanted(), 0);
        set(0, &jpeg).unwrap();
        assert_ne!(route().map, first.map);
        assert_eq!(files(), [route().map.unwrap()]);
        // None can be drawn: not asked for again.
        set(0, b"").unwrap();
        assert_eq!((route().map, route().credit), (None, None));
        assert!(route().map_tried && files().is_empty());
        assert_eq!(wanted(), 0);
    }

    #[test]
    fn no_map_is_asked_for_a_tour_of_the_table() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let mut book = place.books.store.book(id).unwrap();
        let bare = book.routes.len();
        book.routes.push(book.routes[0].clone());
        assert!(wanted_maps(&book).iter().any(|m| m.route == bare));
        book.spreads.push(Spread::Tours {
            routes: vec![bare],
            left_out: false,
        });
        assert!(wanted_maps(&book).iter().all(|m| m.route != bare));
        assert_eq!(wanted_maps(&book).len(), bare);
    }

    #[test]
    fn a_map_the_book_names_stays_whatever_failed() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let store = &place.books.store;
        let folder = store.folder(id);
        let allow = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&folder, mode).unwrap();
        };
        // The book is written, but its folder cannot be opened to be synced.
        allow(0o300);
        let jpeg = std::fs::read(fixture("a.jpg")).unwrap();
        let set = place.books.set_map(Scope::Unowned, id, 0, None, &jpeg);
        allow(0o700);
        assert_eq!(code(set), "io");
        let map = store.book(id).unwrap().routes.remove(0).map.unwrap();
        assert!(folder.join(map).is_file());
    }

    #[test]
    fn a_failed_pdf_leaves_the_old_file() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(Scope::Unowned);
        let out = tempfile::tempdir().unwrap();
        let old = out.path().join("Buch.PDF");
        let before = b"an older book".to_vec();
        std::fs::write(&old, &before).unwrap();
        let photos = place.books.store.folder(id).join(PHOTOS);
        let hidden = photos.with_extension("away");
        std::fs::rename(&photos, &hidden).unwrap();
        let save = |to: &Path| place.books.save_pdf(Scope::Unowned, id, false, to);
        let failed = save(&old).unwrap_err();
        assert_eq!(failed.code, "book_pages");
        // No heading of a day: it may be logged.
        assert_eq!(failed.message, "the pages cannot be made");
        assert_eq!(std::fs::read(&old).unwrap(), before);
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
        // The dialog has asked whether to replace it.
        std::fs::rename(&hidden, &photos).unwrap();
        let saved = save(&old).unwrap();
        assert!(std::fs::read(&old).unwrap().starts_with(b"%PDF"));
        assert_eq!(
            saved.pages,
            place.books.overview(Scope::Unowned).books[0].pages
        );
        assert_eq!(saved.coarse[0].0, "Einband");
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_added_ending_never_replaces_a_file() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let there = out.path().join("buch.pdf");
        std::fs::write(&there, b"mine").unwrap();
        let of = |name: &str| Target::of(&out.path().join(name), data.path());
        assert_eq!(code(of("buch")), "exists");
        assert_eq!(of("buch.pdf").unwrap().pdf, there);
        // Whatever looks like an ending stays.
        let target = of("Tour am 3.10").unwrap();
        assert_eq!(target.pdf, out.path().join("Tour am 3.10.pdf"));
        // One that came meanwhile stays as well.
        std::fs::write(&target.pdf, b"mine").unwrap();
        assert_eq!(code(target.write(b"%PDF")), "exists");
        assert_eq!(std::fs::read(&target.pdf).unwrap(), b"mine");
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
    }

    #[test]
    fn no_pdf_goes_among_the_data_of_base() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let media = data.path().join("media");
        std::fs::create_dir(&media).unwrap();
        let link = out.path().join("link");
        std::os::unix::fs::symlink(&media, &link).unwrap();
        for folder in [data.path(), &media, &link] {
            let target = Target::of(&folder.join("buch.pdf"), data.path());
            assert_eq!(code(target), "in_data_folder");
        }
        let nowhere = Target::of(&out.path().join("no/buch.pdf"), data.path());
        assert_eq!(code(nowhere), "io");
    }

    #[test]
    fn a_check_tells_what_the_book_would_have() {
        let place = Place::new();
        place.add_voice();
        let settings = crate::book_models::tests::settings("http://127.0.0.1:1".into());
        let found = check(&place.app, &[place.tour], &settings).unwrap();
        assert_eq!(found.photos + found.other_days, 2);
        assert_eq!((found.notes, found.untranscribed), (0, 1));
        assert_eq!(found.title, NAME);
        assert_eq!(found.models.problem, Some("ollama_silent"));
        assert_eq!(code(check(&place.app, &[], &settings)), "book_empty");
    }

    #[test]
    fn an_address_elsewhere_is_not_stored() {
        let dir = tempfile::tempdir().unwrap();
        let books = Books::new(dir.path());
        assert_eq!(books.settings(), ModelSettings::default());
        let mut settings = ModelSettings {
            judge: Some("gemma4:31b".into()),
            ..ModelSettings::default()
        };
        books.set_settings(&settings).unwrap();
        assert_eq!(books.settings(), settings);
        settings.address = Some("http://192.168.1.5:11434".into());
        assert_eq!(code(books.set_settings(&settings)), "not_here");
        assert_eq!(books.settings().address, None);
        assert_eq!(books.settings().judge.as_deref(), Some("gemma4:31b"));
        // They are no book.
        assert!(books.overview(Scope::Unowned).books.is_empty());
    }
}
