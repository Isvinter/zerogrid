//! What the page can ask for, and the thread a run works in.

use std::sync::mpsc::{Receiver, channel};

use core_app::App;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::find::{Found, PhotoSays, Within, find, says};
use super::folders::LibraryLabelState;
use super::job::{self, Work};
use super::{LabelState, PhotoLabels, Progress, Wanted, read_tours};
use crate::account::Accounts;
use crate::book_models;
use crate::books::Books;
use crate::build::blocking;
use crate::error::{CommandError, CommandResult};
use crate::faces;
use crate::library::Photos;

/// Tells how far the run is: at most twice a second and before each request to
/// the model, at once when it begins or stops to wait for a book or a text, and
/// once when it is over or stopped: then the state says `running: null`.
const LABELS_EVENT: &str = "photos:labels";

fn tell(handle: &AppHandle, progress: Progress) {
    if let Err(e) = handle.emit(LABELS_EVENT, progress) {
        eprintln!("error: cannot emit {LABELS_EVENT}: {e}");
    }
}

/// Starts a run, or adds to the one there is. A new one tells through what is
/// returned whether it has a model.
fn start(
    handle: &AppHandle,
    wanted: Wanted,
    by_user: bool,
) -> CommandResult<Option<Receiver<Result<(), &'static str>>>> {
    let started = {
        let accounts = handle.state::<Accounts>();
        let _job = accounts.job();
        let labels = handle.state::<PhotoLabels>();
        labels.begin_with(
            &handle.state::<App>(),
            &handle.state::<Photos>(),
            accounts.scope(),
            wanted,
            by_user,
        )?
    };
    let Some(started) = started else {
        return Ok(None);
    };
    let (told, heard) = channel();
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let books = handle.state::<Books>();
        let work = Work {
            app: &handle.state::<App>(),
            accounts: &handle.state::<Accounts>(),
            books: &books,
            photos: &handle.state::<Photos>(),
            labels: &handle.state::<PhotoLabels>(),
            started: &started,
            tell: &|progress| tell(&handle, progress),
            #[cfg(test)]
            prepared: &|| {},
        };
        let open = || book_models::describer(&books.settings());
        // Nobody listens if the run began by itself.
        job::run(&work, open, |opened| {
            let _ = told.send(opened);
        });
    });
    Ok(Some(heard))
}

/// Reads what is new in the tours and hands labels over, in a thread of its own;
/// then faces are searched, if the user wants that.
/// To be called when photos came into a tour or a folder, or the user deleted some of
/// a tour, whose faces go then; not while a job is held. One that comes while
/// that thread is at work is followed by one more look. Does nothing before Base
/// is set up.
pub fn read_tours_in_background(handle: &AppHandle) {
    let Some(labels) = handle.try_state::<PhotoLabels>() else {
        return;
    };
    if !labels.reading_tours.request() {
        return;
    }
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.state::<PhotoLabels>().reading_tours.run(|| {
            read_tours(
                &handle.state::<App>(),
                &handle.state::<Accounts>(),
                &handle.state::<Photos>(),
            );
        });
        // What was read may have faces on it.
        faces::commands::search_by_itself(&handle);
    });
}

/// Labels the photos of these tours without a word if that cannot be done.
pub fn start_by_itself(handle: &AppHandle, tours: Vec<Uuid>) {
    // The code alone: the message could name a tour.
    let wanted = Wanted {
        tours: Some(&tours),
        folders: false,
    };
    if let Err(e) = start(handle, wanted, false) {
        eprintln!("error: the photos of a book are not labelled: {}", e.code);
    }
}

/// Labels the photos of these tours, or of all, and with `folders` those of all
/// photo folders after them, in the background; returns once a model is found,
/// or the code why none is, as `book_models` has it. While a run goes on, it
/// takes them on as well; if it then finds no model, that is the `problem` of
/// the state. Without a photo to label nothing starts, and no event follows.
#[tauri::command]
pub async fn photo_labels_start(
    handle: AppHandle,
    tours: Option<Vec<Uuid>>,
    folders: Option<bool>,
) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let wanted = Wanted {
            tours: tours.as_deref(),
            folders: folders.unwrap_or_default(),
        };
        let Some(heard) = start(handle, wanted, true)? else {
            return Ok(());
        };
        let opened = heard.recv().unwrap_or(Err("unknown"));
        opened.map_err(|code| CommandError::new(code, "no model can label photos"))
    })
    .await
}

/// Over at once; what is done stays.
#[tauri::command]
pub async fn photo_labels_stop(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        if let Some(progress) = handle.state::<PhotoLabels>().stop() {
            tell(handle, progress);
        }
        Ok(())
    })
    .await
}

/// Reads all labels of these tours: not for each event of a run.
#[tauri::command]
pub async fn photo_labels_state(
    handle: AppHandle,
    tours: Option<Vec<Uuid>>,
) -> CommandResult<LabelState> {
    blocking(handle, move |handle| {
        let scope = handle.state::<Accounts>().scope();
        let labels = handle.state::<PhotoLabels>();
        labels.told(&handle.state::<App>(), scope, tours.as_deref())
    })
    .await
}

/// Of all photos, in tours and folders. Reads all labels, as above.
#[tauri::command]
pub async fn library_label_state(handle: AppHandle) -> CommandResult<LibraryLabelState> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        let labels = handle.state::<PhotoLabels>();
        labels.told_of_library(&handle.state::<App>(), &handle.state::<Photos>(), scope)
    })
    .await
}

/// What a photo of a tour shows, and who is on it.
#[tauri::command]
pub async fn photo_label(handle: AppHandle, media: Uuid) -> CommandResult<PhotoSays> {
    blocking(handle, move |handle| {
        says(&handle.state::<App>(), &handle.state::<Photos>(), media)
    })
    .await
}

/// By what they show and by the names of who is on them. `shows`: the stored name of a
/// kind; `people` finds all photos with people.
#[tauri::command]
pub async fn photo_find(
    handle: AppHandle,
    text: String,
    shows: Option<String>,
    within: Within,
) -> CommandResult<Found> {
    blocking(handle, move |handle| {
        let (app, photos) = (handle.state::<App>(), handle.state::<Photos>());
        find(&app, &photos, &text, shows.as_deref(), &within)
    })
    .await
}
