//! What the page can ask for, and the threads the work is done in.

use core_app::App;
use core_storage::Scope;
use photo_library::{Library, Owner};
use tauri::{AppHandle, Emitter, Manager};

use super::job::{self, RENEW_EVERY, Work};
use super::{Faces, FacesState, Started, threads};
use crate::account::Accounts;
use crate::build::blocking;
use crate::error::{CommandError, CommandResult};
use crate::library::{Photos, zone};
use crate::photo_labels::commands::read_tours_in_background;

/// Tells the [`FacesState`] of the open account: at most twice a second while faces
/// are searched or the model is loaded, and at once when that begins or is over, and
/// when it is known anew who is who.
const RUN_EVENT: &str = "faces:run";

fn state(handle: &AppHandle) -> CommandResult<FacesState> {
    let photos = handle.state::<Photos>();
    let scope = handle.state::<Accounts>().scope();
    photos.faces.told(photos.library()?, scope)
}

fn emit(handle: &AppHandle) {
    // Without an account nothing is told.
    let Ok(state) = state(handle) else { return };
    if let Err(e) = handle.emit(RUN_EVENT, state) {
        eprintln!("error: cannot emit {RUN_EVENT}: {e}");
    }
}

/// Tells the state at once.
pub(super) fn tell(handle: &AppHandle) {
    let photos = handle.state::<Photos>();
    photos.faces.tell(true, || emit(handle));
}

/// Runs `operation` for the open account, which stays until it is done, and tells
/// what is so now.
async fn with_faces<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&AppHandle, &Faces, &Library, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let done = {
            let accounts = handle.state::<Accounts>();
            let _job = accounts.job();
            let photos = handle.state::<Photos>();
            operation(handle, &photos.faces, photos.library()?, accounts.scope())
        };
        tell(handle);
        done
    })
    .await
}

fn run(handle: &AppHandle, started: Option<Started>) {
    let Some(started) = started else { return };
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        job::run(&Work {
            app: &handle.state::<App>(),
            accounts: &handle.state::<Accounts>(),
            photos: &handle.state::<Photos>(),
            started: &started,
            threads: threads(),
            open: &|file| handle.state::<Photos>().faces.model.open(file),
            tell: &|| emit(&handle),
            renew: &|| renew_in_background(&handle),
            renew_every: RENEW_EVERY,
        });
    });
}

/// Works out anew who is who, in a thread of its own; asked for meanwhile, once
/// more. To be called when faces came or went. Does nothing if nothing changed.
pub fn renew_in_background(handle: &AppHandle) {
    let Some(photos) = handle.try_state::<Photos>() else {
        return;
    };
    // Whoever opens the photos hears that they are broken.
    if photos.library().is_err() || !photos.faces.renewing.request() {
        return;
    }
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photos = handle.state::<Photos>();
        photos.faces.renewing.run(|| {
            let (app, accounts) = (handle.state::<App>(), handle.state::<Accounts>());
            let renewed = photos
                .library()
                .and_then(|library| photos.faces.who.renew(&app, &accounts, library, &zone()));
            if let Err(e) = renewed {
                eprintln!("error: it is not known anew who is who: {}", e.code);
            }
            tell(&handle);
        });
    });
}

/// To be called after the user said something of faces or persons, not while a job is
/// held: [`Faces::who`] has it when this returns, and what follows from it for other
/// faces some seconds later.
pub fn changed(handle: &AppHandle) -> CommandResult<()> {
    let photos = handle.state::<Photos>();
    let accounts = handle.state::<Accounts>();
    let laid = photos.faces.who.lay_over(&accounts, photos.library()?);
    renew_in_background(handle);
    laid
}

/// Searches what is new, if the user wants that and nothing speaks against it. Says
/// also who is who, if photos went.
pub fn search_by_itself(handle: &AppHandle) {
    let Some(photos) = handle.try_state::<Photos>() else {
        return;
    };
    let Ok(library) = photos.library() else {
        return;
    };
    let begun = {
        let accounts = handle.state::<Accounts>();
        let _job = accounts.job();
        match accounts.scope() {
            Scope::Nobody => return,
            scope => photos.faces.begin_by_itself(library, scope),
        }
    };
    match begun {
        // It says who is who at its end.
        Ok(Some(started)) => run(handle, Some(started)),
        Ok(None) => renew_in_background(handle),
        Err(e) => eprintln!("error: no faces are searched: {}", e.code),
    }
}

/// Whether the photos of tours are to be read when Base starts: also if no faces are
/// searched any more, as one with faces may have been deleted since.
pub(crate) fn reads_tours(library: &Library, owner: Owner) -> CommandResult<bool> {
    Ok(library.has_people(owner)?)
}

/// As [`search_by_itself`], but reads the tours first, which nobody may have done
/// without a photo folder: when Base starts, an account opens or the search is turned
/// on.
pub fn start_by_itself(handle: &AppHandle) {
    let photos = handle.state::<Photos>();
    let Ok(library) = photos.library() else {
        return;
    };
    let owner = crate::books::owner_of(handle.state::<Accounts>().scope());
    match owner.and_then(|owner| reads_tours(library, owner)) {
        // The search begins at its end, if it is on.
        Ok(true) => {
            renew_in_background(handle);
            read_tours_in_background(handle);
        }
        Ok(false) => renew_in_background(handle),
        // Nobody is signed in.
        Err(e) if e.code == "not_signed_in" => {}
        Err(e) => eprintln!("error: no faces are searched: {}", e.code),
    }
}

#[tauri::command]
pub async fn faces_state(handle: AppHandle) -> CommandResult<FacesState> {
    // A read: it never waits for a change of the account.
    blocking(handle, state).await
}

/// Has the model loaded, 261 MB, and returns at once; `faces:run` tells the rest.
/// Without effect if it is there or being loaded. Codes: `faces_model_download`; the
/// `problem` of the state may be this one too, `faces_model_broken`,
/// `faces_model_space` or `faces_model_write`.
#[tauri::command]
pub async fn faces_model_load(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        let photos = handle.state::<Photos>();
        let place = photos.faces.model.url();
        let place = place.map_err(|code| CommandError::new(code, "no place for the model"))?;
        let Some(loading) = photos.faces.model.begin() else {
            return Ok(());
        };
        tell(handle);
        let handle = handle.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let faces = &handle.state::<Photos>().faces;
            let progress = || faces.tell(false, || emit(&handle));
            let is_there = faces.model.load(&loading, &place, &progress);
            tell(&handle);
            if is_there {
                start_by_itself(&handle);
            }
        });
        Ok(())
    })
    .await
}

/// Ends the loading within a second; nothing of it is kept.
#[tauri::command]
pub async fn faces_model_cancel(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        handle.state::<Photos>().faces.model.cancel();
        Ok(())
    })
    .await
}

/// Turns the search on, which then begins by itself, or off: all that is known of
/// faces and persons stays.
#[tauri::command]
pub async fn faces_set_on(handle: AppHandle, on: bool) -> CommandResult<()> {
    let of_app = handle.clone();
    with_faces(handle, move |_, faces, library, scope| {
        faces.set_on(library, scope, on)
    })
    .await?;
    if on {
        blocking(of_app, |handle| {
            start_by_itself(handle);
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// Searches, or goes on after `faces_stop`. Codes: `faces_off`, `faces_model_missing`,
/// `faces_model_broken`.
#[tauri::command]
pub async fn faces_start(handle: AppHandle) -> CommandResult<()> {
    with_faces(handle, |handle, faces, library, scope| {
        run(handle, faces.begin(library, scope)?);
        Ok(())
    })
    .await
}

/// Over at once; what was found stays. The search does not begin by itself again
/// before the next start of Base.
#[tauri::command]
pub async fn faces_stop(handle: AppHandle) -> CommandResult<()> {
    with_faces(handle, |_, faces, _, _| {
        faces.pause();
        Ok(())
    })
    .await
}
