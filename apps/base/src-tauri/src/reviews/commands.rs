//! What the page can ask for.
//!
//! Codes of all: `not_signed_in`, `not_found`, `account_changed` if another account was
//! opened meanwhile, `review_damaged`, `review_newer`, `io`; those of the photo folders and
//! of the tours where these are read.

use core_app::App;
use core_book::review::{OutlineEdit, ReviewAsked};
use core_storage::Scope;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::Reviews;
use super::forms::{OpenReview, ReviewForm, ReviewsOverview};
use super::gathered::Sources;
use crate::account::Accounts;
use crate::build::blocking;
use crate::error::CommandResult;
use crate::library::{Photos, zone};

const CHANGED_EVENT: &str = "reviews:changed";

fn changed(handle: &AppHandle) {
    if let Err(e) = handle.emit(CHANGED_EVENT, ()) {
        eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
    }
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
