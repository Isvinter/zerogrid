//! What the page can ask for, and the thread a book is made in.

use std::path::Path;

use core_app::App;
use core_book::{Edit, Problem, Which, from_tours, texts};
use core_storage::Scope;
use percent_encoding::percent_decode_str;
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::forms::{BooksOverview, Candidates, OpenBook, OrderForm};
use super::{Books, Started, not_found, owner_of};
use crate::account::Accounts;
use crate::book_job::{self, Work};
use crate::book_models::{ModelSettings, ModelState};
use crate::build::blocking;
use crate::error::{CommandError, CommandResult};
use crate::pdf_file::SavedPdf;
use crate::{photo_labels, whisper};

const CHANGED_EVENT: &str = "books:changed";
const PROGRESS_EVENT: &str = "books:progress";

/// What a book of some tours would be made of.
#[derive(Debug, PartialEq, Serialize)]
pub struct BookCheck {
    /// Without those of other days.
    pub(super) photos: usize,
    pub(super) other_days: usize,
    pub(super) notes: usize,
    /// Voice notes without a text.
    pub(super) untranscribed: usize,
    pub(super) speech_ready: bool,
    pub(super) title: String,
    pub(super) models: ModelState,
}

pub(super) fn check(
    app: &App,
    tours: &[Uuid],
    settings: &ModelSettings,
) -> CommandResult<BookCheck> {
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
        let book = started.book;
        make(&handle, &started, plain);
        // Only now, as labelling waits for books. Nobody asked for it, so
        // nobody hears if no model can do it.
        let tours = handle.state::<Books>().tours_of_finished(book);
        if !plain && !tours.is_empty() {
            photo_labels::commands::start_by_itself(&handle, tours);
        }
    });
}

fn make(handle: &AppHandle, started: &Started, plain: bool) {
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
/// models. `book_busy` while one is being made, or a calendar.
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

/// Changes a finished book and gives it back; if that fails, nothing changed,
/// but for `io`: then the change may be stored all the same, so read the book
/// again. `book_busy` only for the one that is being made. `books:changed` does
/// not follow.
#[tauri::command]
pub async fn book_edit(handle: AppHandle, id: Uuid, edit: Edit) -> CommandResult<OpenBook> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        // A new photo is read from the tours of the account.
        let _job = accounts.job();
        let books = handle.state::<Books>();
        books.edit(&handle.state::<App>(), accounts.scope(), id, edit)
    })
    .await
}

/// The photos that can take the place of `photo` on a spread, or on the cover
/// if there is no `spread`.
#[tauri::command]
pub async fn book_candidates(
    handle: AppHandle,
    id: Uuid,
    spread: Option<usize>,
    photo: Uuid,
) -> CommandResult<Candidates> {
    with_books(handle.clone(), move |books, scope| {
        books.candidates(&handle.state::<App>(), scope, id, spread, photo)
    })
    .await
}

/// Another text for a place of the book, only proposed: nothing is stored.
/// `null` if the model had none that is good enough, or there is nothing to
/// write from. `book_busy` while any book or calendar is being made,
/// `book_rewriting` while another text is written. `wish`: what the user wants
/// of the text; `wish_too_long` above [`core_book::WISH_CHARS`].
#[tauri::command]
pub async fn book_rewrite(
    handle: AppHandle,
    id: Uuid,
    which: Which,
    wish: Option<String>,
) -> CommandResult<Option<String>> {
    // No job: a change of the account must not wait for the model.
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let books = handle.state::<Books>();
        books.rewrite(&|| accounts.scope(), id, which, wish.as_deref())
    })
    .await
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
