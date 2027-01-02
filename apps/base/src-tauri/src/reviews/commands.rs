//! What the page can ask for, and the thread a review is made in.
//!
//! Codes of all: `not_signed_in`, `not_found`, `account_changed` if another account was
//! opened meanwhile, `review_damaged`, `review_newer`, `io`; those of the photo folders and
//! of the tours where these are read.

use std::path::Path;

use core_app::App;
use core_book::review::{At, OutlineEdit, ReviewAsked, ReviewEdit, ReviewPage};
use core_storage::Scope;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::candidates::Candidates;
use super::forms::{DayPhoto, OpenReview, ReviewForm, ReviewsOverview};
use super::gathered::Sources;
use super::job::{self, Work};
use super::rewrite::Rewritten;
use super::{Reviews, Started};
use crate::account::Accounts;
use crate::books::{Books, owner_of};
use crate::build::blocking;
use crate::error::CommandResult;
use crate::library::{Photos, zone};
use crate::pdf_file::SavedPdf;

const CHANGED_EVENT: &str = "reviews:changed";
const PROGRESS_EVENT: &str = "reviews:progress";

fn changed(handle: &AppHandle) {
    if let Err(e) = handle.emit(CHANGED_EVENT, ()) {
        eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
    }
}

/// Ends a run, also when it panics.
struct End(AppHandle);

impl Drop for End {
    fn drop(&mut self) {
        self.0.state::<Reviews>().end();
        changed(&self.0);
    }
}

fn make(handle: &AppHandle, started: &Started, plain: bool) {
    let _end = End(handle.clone());
    let reviews = handle.state::<Reviews>();
    let accounts = handle.state::<Accounts>();
    let is_open = || owner_of(accounts.scope()).is_ok_and(|owner| owner == started.owner);
    let settings = (!plain).then(|| handle.state::<Books>().settings());
    job::run(&Work {
        reviews: &reviews,
        from: Sources {
            app: &handle.state::<App>(),
            photos: &handle.state::<Photos>(),
            accounts: &accounts,
            zone: &zone(),
        },
        review: started.review,
        stop: &started.stop,
        models: settings.as_ref(),
        tell: &|stage, done, total| {
            let progress = reviews.progress(stage, done, total);
            if let Some(progress) = progress.filter(|_| is_open())
                && let Err(e) = handle.emit(PROGRESS_EVENT, progress)
            {
                eprintln!("error: cannot emit {PROGRESS_EVENT}: {e}");
            }
        },
    });
}

/// Starts to make the book in the background.
async fn begin(handle: AppHandle, id: Uuid, plain: bool) -> CommandResult<()> {
    let started = storing(handle.clone(), move |reviews, scope| {
        reviews.begin(scope, id, &core_share::free_space)
    });
    let started = started.await?;
    changed(&handle);
    tauri::async_runtime::spawn_blocking(move || make(&handle, &started, plain));
    Ok(())
}

/// Runs `operation` with the reviews and the scope of the page.
async fn with_reviews<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Reviews, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let scope = handle.state::<Accounts>().scope();
        operation(&handle.state::<Reviews>(), scope)
    })
    .await
}

/// As [`with_reviews`], for what stores something: no other account can be opened
/// meanwhile, so nothing is stored for one that is gone.
async fn storing<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Reviews, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let _job = accounts.job();
        operation(&handle.state::<Reviews>(), accounts.scope())
    })
    .await
}

/// With what a review is gathered from. What stores something sees to it that no other
/// account is opened meanwhile.
async fn gathering<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Reviews, &Sources) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let sources = Sources {
            app: &handle.state::<App>(),
            photos: &handle.state::<Photos>(),
            accounts: &handle.state::<Accounts>(),
            zone: &zone(),
        };
        operation(&handle.state::<Reviews>(), &sources)
    })
    .await
}

/// The reviews of the account, the newest first, and the one that is being made.
#[tauri::command]
pub async fn reviews_overview(handle: AppHandle) -> CommandResult<ReviewsOverview> {
    with_reviews(handle, |reviews, scope| Ok(reviews.overview(scope))).await
}

/// What a form for a new one can offer.
#[tauri::command]
pub async fn review_form(handle: AppHandle) -> CommandResult<ReviewForm> {
    gathering(handle, |_, from| ReviewForm::of(from)).await
}

/// Whether all photos of a folder count as taken outdoors. It holds for all reviews; a list
/// that is open is out of date by that.
#[tauri::command]
pub async fn review_set_outdoor(handle: AppHandle, folder: Uuid, on: bool) -> CommandResult<()> {
    gathering(handle, move |_, from| from.set_outdoor(folder, on)).await
}

/// Gathers everything of the period, which takes some seconds, and returns the id of the
/// new draft. `review_nothing` with `reasons` if there is nothing for a list,
/// `review_period` for days in the wrong order or more than twelve months,
/// `review_too_long` with `most` for the title or the line below it, `invalid`.
#[tauri::command]
pub async fn review_compose(handle: AppHandle, asked: ReviewAsked) -> CommandResult<Uuid> {
    let composed = gathering(handle.clone(), move |reviews, from| {
        reviews.compose(from, asked)
    });
    let id = composed.await?;
    changed(&handle);
    Ok(id)
}

/// A review with its list, or with its pages once it is finished; while it is being made
/// with neither. The list takes some seconds if something changed since.
#[tauri::command]
pub async fn review_open(handle: AppHandle, id: Uuid) -> CommandResult<OpenReview> {
    gathering(handle, move |reviews, from| reviews.open(from, id)).await
}

/// The remarks of a review, for the list of all: at once, as its own list is not gathered.
#[tauri::command]
pub async fn review_remarks(handle: AppHandle, id: Uuid) -> CommandResult<Vec<String>> {
    with_reviews(handle, move |reviews, scope| reviews.remarks(scope, id)).await
}

/// The photos of a row of the list that are there, in the order of time. `review_not_here`,
/// `review_finished` and `book_busy` as for `review_edit`.
#[tauri::command]
pub async fn review_day_photos(
    handle: AppHandle,
    id: Uuid,
    at: At,
) -> CommandResult<Vec<DayPhoto>> {
    gathering(handle, move |reviews, from| {
        reviews.day_photos(from, id, at)
    })
    .await
}

/// Changes the list and gives the review back. If it is refused, nothing changed:
/// `review_not_here` for what is not in the list any more, `review_recorded` for the kind
/// of a recorded day, `review_only_day`, `review_month`, `review_too_long` with `most`,
/// `review_finished`, and `book_busy` for the one that is being made. `reviews:changed`
/// does not follow.
#[tauri::command]
pub async fn review_edit(
    handle: AppHandle,
    id: Uuid,
    edit: OutlineEdit,
) -> CommandResult<OpenReview> {
    gathering(handle, move |reviews, from| reviews.edit(from, id, edit)).await
}

/// "Neu zusammenstellen": from the tours and photos as they are now, with the changes of
/// the user. `review_finished`, `book_busy` as for `review_edit`.
#[tauri::command]
pub async fn review_renew(handle: AppHandle, id: Uuid) -> CommandResult<OpenReview> {
    gathering(handle, move |reviews, from| reviews.renew(from, id)).await
}

/// Returns at once; the book is made in the background from what there is by then.
/// `plain`: without a model. `book_busy` while something is being made, `review_nothing`
/// with `reasons` for a list without a tick, `review_no_space`, `review_finished`.
#[tauri::command]
pub async fn review_create(handle: AppHandle, id: Uuid, plain: bool) -> CommandResult<()> {
    begin(handle, id, plain).await
}

/// The review stops soon: a photo or a request to the model is finished first.
#[tauri::command]
pub async fn review_cancel(handle: AppHandle) -> CommandResult<()> {
    with_reviews(handle, |reviews, scope| reviews.cancel(scope)).await
}

/// Goes on with one that was begun. Codes: as `review_create`.
#[tauri::command]
pub async fn review_resume(handle: AppHandle, id: Uuid, plain: bool) -> CommandResult<()> {
    begin(handle, id, plain).await
}

/// "Liste ändern …": a new draft with the list of a finished one, which stays as it is.
/// Returns the id of the draft. `review_no_space`; `not_found` for one without a book.
#[tauri::command]
pub async fn review_change_list(handle: AppHandle, id: Uuid) -> CommandResult<Uuid> {
    let draft = storing(handle.clone(), move |reviews, scope| {
        reviews.change_list(scope, id, &core_share::free_space)
    });
    let draft = draft.await?;
    changed(&handle);
    Ok(draft)
}

/// Changes a finished review and gives it back. If it is refused, nothing changed:
/// `review_not_in_book` for a page, a field or a photo that is not there, `review_changed` if
/// another photo is there by now, `review_no_other`, `review_crop`, `review_no_proposal`,
/// `review_too_long` with `most`, `review_photo` and `review_photo_gone` for a new one, and
/// `book_busy` for the one that is being made. `reviews:changed` does not follow.
///
/// Of one that was made before it could be changed, the first change that brings other photos
/// onto its pages takes some seconds. It is `book_busy` while anything is being made, and
/// `review_values_away` while its tours have no values, as just after an update of Base.
#[tauri::command]
pub async fn review_change(
    handle: AppHandle,
    id: Uuid,
    edit: ReviewEdit,
) -> CommandResult<OpenReview> {
    gathering(handle, move |reviews, from| {
        reviews.change_book(from, id, edit)
    })
    .await
}

/// Takes back the last change of a finished review and gives it back; if there is none, it
/// stays as it is. `book_busy` as for `review_change`.
#[tauri::command]
pub async fn review_undo(handle: AppHandle, id: Uuid) -> CommandResult<OpenReview> {
    storing(handle, move |reviews, scope| reviews.undo(scope, id)).await
}

/// Makes a second one of a finished review and gives that back; an empty title is that of the
/// first. `review_too_long` with `most`, `review_no_space`, `book_busy` as for
/// `review_change`.
#[tauri::command]
pub async fn review_copy(handle: AppHandle, id: Uuid, title: String) -> CommandResult<OpenReview> {
    let copy = storing(handle.clone(), move |reviews, scope| {
        reviews.copy(scope, id, &title, &core_share::free_space)
    });
    let copy = copy.await?;
    changed(&handle);
    Ok(copy)
}

/// The photos a page of a finished review can have. Codes besides: `review_not_in_book`, also
/// for a page that takes none, and `book_busy` as for `review_change`.
#[tauri::command]
pub async fn review_candidates(
    handle: AppHandle,
    id: Uuid,
    page: ReviewPage,
) -> CommandResult<Candidates> {
    gathering(handle, move |reviews, from| {
        reviews.candidates(from, id, page)
    })
    .await
}

/// Another text for a chapter of a finished review, which counts from 0; only proposed:
/// nothing is stored. Takes a minute or so. `wish`: what the user wants of the text. Codes
/// besides: `review_not_in_book`, `review_no_text` for a month, `wish_too_long` above
/// [`core_book::WISH_CHARS`], `book_busy` while anything is being made, `book_rewriting`
/// while another text is written, also of a book, `review_rewrite_stopped`,
/// `review_values_away` as for `review_change`, `review_no_prover` if the model that judges
/// cannot read, and those of the models: `no_model`, `not_here`, `ollama_silent`,
/// `ollama_old`, `ollama_error`, `model_gone`.
#[tauri::command]
pub async fn review_rewrite(
    handle: AppHandle,
    id: Uuid,
    chapter: usize,
    wish: Option<String>,
) -> CommandResult<Rewritten> {
    // No job: a change of the account must not wait for the model.
    let books = handle.clone();
    gathering(handle, move |reviews, from| {
        reviews.rewrite(from, &books.state::<Books>(), id, chapter, wish.as_deref())
    })
    .await
}

/// Stops the writing of a text for the open account; nothing happens if there is none. The
/// answer of `review_rewrite` follows as soon as the model is done with its sentence.
#[tauri::command]
pub async fn review_rewrite_stop(handle: AppHandle) -> CommandResult<()> {
    with_reviews(handle, |reviews, scope| reviews.stop_rewriting(scope)).await
}

/// Saves the review at `path`, to look at or for a printer, then with empty pages at its
/// end, which count too. `.pdf` is added if it is missing; `exists` if there is a file of
/// that name then, `in_data_folder`, `review_pages`.
#[tauri::command]
pub async fn review_pdf(
    handle: AppHandle,
    id: Uuid,
    print: bool,
    path: String,
) -> CommandResult<SavedPdf> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let reviews = handle.state::<Reviews>();
        reviews.save_pdf(&|| accounts.scope(), id, print, Path::new(&path))
    })
    .await
}

/// `book_busy` for the one that is being made: cancel it first.
#[tauri::command]
pub async fn review_delete(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    let deleted = storing(handle.clone(), move |reviews, scope| {
        reviews.delete(scope, id)
    });
    deleted.await?;
    changed(&handle);
    Ok(())
}

/// How many would go with the open account.
#[tauri::command]
pub async fn reviews_of_account(handle: AppHandle) -> CommandResult<usize> {
    with_reviews(handle, |reviews, scope| Ok(reviews.count(scope))).await
}
