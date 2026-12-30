//! What the page can ask for, and the thread a run works in.

use std::path::Path;

use core_app::App;
use core_storage::Scope;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::find::{Found, Query, zone};
use super::job::{self, Told, Work};
use super::on_tour::FolderPhoto;
use super::photo::PhotoInfo;
use super::{FolderView, Photos, Started};
use crate::account::Accounts;
use crate::build::blocking;
use crate::error::CommandResult;
use crate::faces;
use crate::photo_labels::commands::read_tours_in_background;

/// Tells how far a folder is, at most twice a second, and once when that is over
/// or stopped: see [`Told`].
const READING_EVENT: &str = "library:reading";

fn tell(handle: &AppHandle, told: Told) {
    if let Err(e) = handle.emit(READING_EVENT, told) {
        eprintln!("error: cannot emit {READING_EVENT}: {e}");
    }
}

fn tell_over(handle: &AppHandle, folders: impl IntoIterator<Item = Uuid>) {
    for folder in folders {
        tell(handle, Told::over(folder, None));
    }
}

/// Runs `operation` for the open account, which stays until it is done.
async fn with_photos<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&AppHandle, &Photos, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let _job = accounts.job();
        operation(handle, &handle.state::<Photos>(), accounts.scope())
    })
    .await
}

/// Has this folder read, or all. The account must not change meanwhile.
fn read(handle: &AppHandle, begun: CommandResult<Option<Started>>) -> CommandResult<()> {
    let Some(started) = begun? else {
        return Ok(());
    };
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        job::run(&Work {
            read_tours: &|| read_tours_in_background(&handle),
            photos: &handle.state::<Photos>(),
            accounts: &handle.state::<Accounts>(),
            started: &started,
            tell: &|told| tell(&handle, told),
            #[cfg(test)]
            hold: &|| {},
        });
        // Also if it was stopped: what was read stays.
        faces::commands::search_by_itself(&handle);
    });
    Ok(())
}

/// Has a folder read whose change is stored already: that holds, also if the
/// reading cannot begin.
fn read_changed(handle: &AppHandle, photos: &Photos, scope: Scope, folder: Uuid) {
    if let Err(e) = read(handle, photos.begin(scope, Some(folder))) {
        eprintln!("error: a photo folder is not read: {}", e.code);
    }
}

/// Looks for new photos in all folders: when Base starts or an account opens.
pub fn start_by_itself(handle: &AppHandle) {
    let accounts = handle.state::<Accounts>();
    let _job = accounts.job();
    let (photos, scope) = (handle.state::<Photos>(), accounts.scope());
    // Whoever opens the photos hears that they are broken.
    if scope == Scope::Nobody || photos.library.is_err() {
        return;
    }
    if let Err(e) = read(handle, photos.begin_by_itself(scope)) {
        eprintln!("error: the photo folders are not read: {}", e.code);
    }
}

/// In the order they were added.
#[tauri::command]
pub async fn library_folders(handle: AppHandle) -> CommandResult<Vec<FolderView>> {
    // A read: it never waits for a change of the account.
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Photos>().folders(scope)
    })
    .await
}

/// How many folders go with the open account.
#[tauri::command]
pub async fn library_folder_count(handle: AppHandle) -> CommandResult<usize> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Photos>().count(scope)
    })
    .await
}

/// Adds a folder, which is then read next; returns its id. Codes:
/// `folder_missing`, `folder_unreadable`, `folder_nested`, `in_data_folder`.
#[tauri::command]
pub async fn library_folder_add(handle: AppHandle, path: String) -> CommandResult<Uuid> {
    with_photos(handle, move |handle, photos, scope| {
        let folder = photos.add(scope, Path::new(&path))?;
        read_changed(handle, photos, scope, folder);
        Ok(folder)
    })
    .await
}

/// The same folder at another place, where it is read next. Codes as for
/// `library_folder_add`.
#[tauri::command]
pub async fn library_folder_move(
    handle: AppHandle,
    folder: Uuid,
    path: String,
) -> CommandResult<()> {
    with_photos(handle, move |handle, photos, scope| {
        if photos.move_to(scope, folder, Path::new(&path))? {
            tell_over(handle, [folder]);
        }
        read_changed(handle, photos, scope, folder);
        Ok(())
    })
    .await
}

/// Forgets a folder and what is known of its photos, not the photos themselves.
/// `library_reading` while another folder is read or waits for it.
#[tauri::command]
pub async fn library_folder_remove(handle: AppHandle, folder: Uuid) -> CommandResult<()> {
    with_photos(handle.clone(), move |handle, photos, scope| {
        if photos.remove(scope, folder)? {
            tell_over(handle, [folder]);
        }
        Ok(())
    })
    .await?;
    // Faces went with the photos.
    faces::commands::renew_in_background(&handle);
    Ok(())
}

/// Reads what is new in this folder, which is next then, or in all. Returns at
/// once; `library:reading` tells the rest.
#[tauri::command]
pub async fn library_read(handle: AppHandle, folder: Option<Uuid>) -> CommandResult<()> {
    with_photos(handle, move |handle, photos, scope| {
        read(handle, photos.begin(scope, folder))
    })
    .await
}

/// Over at once, for all folders; what was read stays.
#[tauri::command]
pub async fn library_read_stop(handle: AppHandle) -> CommandResult<()> {
    with_photos(handle, |handle, photos, _| {
        tell_over(handle, photos.stop());
        Ok(())
    })
    .await
}

/// Forgets the photos whose files are missing; returns how many.
/// `library_reading` while a folder is read or waits for it.
#[tauri::command]
pub async fn library_tidy(handle: AppHandle) -> CommandResult<usize> {
    let tidied = with_photos(handle.clone(), |_, photos, scope| photos.tidy(scope)).await?;
    // Faces went with the photos.
    faces::commands::renew_in_background(&handle);
    Ok(tidied)
}

/// How many photos `library_tidy` would forget now.
#[tauri::command]
pub async fn library_tidy_count(handle: AppHandle) -> CommandResult<usize> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Photos>().tidy_count(scope)
    })
    .await
}

/// The first 500 files and subfolders that the last reading could not read,
/// relative to the folder; `left_out.unreadable` counts all. For display only.
#[tauri::command]
pub async fn library_unreadable(handle: AppHandle, folder: Uuid) -> CommandResult<Vec<String>> {
    blocking(handle, move |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Photos>().unreadable(scope, folder)
    })
    .await
}

/// The photos of tours and folders that fit, by month.
#[tauri::command]
pub async fn library_find(handle: AppHandle, query: Query) -> CommandResult<Found> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        photos.find(&handle.state::<App>(), &query, &zone())
    })
    .await
}

/// The photos of the folders that were taken on this tour or flight, by time. None if
/// there is no library or nobody is signed in. Codes: `not_found`, and `busy` if the
/// account changed meanwhile.
#[tauri::command]
pub async fn library_on_tour(handle: AppHandle, track: Uuid) -> CommandResult<Vec<FolderPhoto>> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        photos.on_tour(&handle.state::<App>(), track, &zone())
    })
    .await
}

/// What there is to say of a photo that was found; `tour` as in the hit.
#[tauri::command]
pub async fn library_photo(handle: AppHandle, id: Uuid, tour: bool) -> CommandResult<PhotoInfo> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        photos.info(&handle.state::<App>(), id, tour, &zone())
    })
    .await
}

/// Shows the file of a photo of a folder in the file manager. Codes: `not_found`,
/// `file_away`, `file_manager`.
#[tauri::command]
pub async fn library_show_file(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        photos.show_file(&handle.state::<App>(), id, |path| {
            tauri_plugin_opener::reveal_item_in_dir(path)
        })
    })
    .await
}
