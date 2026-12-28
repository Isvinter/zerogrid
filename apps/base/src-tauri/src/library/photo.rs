//! What the large view says of a photo, and its file in the file manager.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::Path;

use core_app::App;
use jiff::tz::TimeZone;
use photo_library::{Library, LibraryError, Owner};
use serde::Serialize;
use uuid::Uuid;

use super::Photos;
use super::find::{civil_of, local_of};
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::photo_labels::{LabelView, to_tour};

/// Without `Debug`: it is private.
#[derive(Serialize)]
pub struct PhotoInfo {
    /// `2026-02-03`, in local time.
    pub day: Option<String>,
    /// `14:05`; `None` if only the day is known.
    pub clock: Option<String>,
    /// Its tour with the name.
    pub tour: Option<(Uuid, Option<String>)>,
    /// Of a photo of a folder: where it is, or was when its folder was read last.
    /// Names that are no text are not whole.
    pub path: Option<String>,
    /// Whether the file is there now.
    pub here: bool,
    /// If it is not: whether a folder that has it is connected now, so that only
    /// the file is gone. Always `true` for photos of tours and those that are here.
    pub folder_here: bool,
    pub label: Option<LabelView>,
}

/// Day and time of day of a local time.
fn told(local_ms: Option<i64>, day_only: bool) -> (Option<String>, Option<String>) {
    let Some(time) = local_ms.and_then(civil_of) else {
        return (None, None);
    };
    let clock = (!day_only).then(|| time.strftime("%H:%M").to_string());
    (Some(time.date().to_string()), clock)
}

fn of_tour(app: &App, id: Uuid, zone: &TimeZone) -> CommandResult<PhotoInfo> {
    let (photo, here) = app.tour_photo(id)?;
    let (day, clock) = told(photo.time_ms.and_then(|ms| local_of(ms, zone)), false);
    let head = app.tour_heads(&HashSet::from([photo.track]))?;
    let name = head.into_values().next().and_then(|head| head.name);
    Ok(PhotoInfo {
        day,
        clock,
        tour: Some((photo.track, name)),
        path: None,
        here,
        folder_here: true,
        label: photo.label.map(LabelView::from),
    })
}

fn of_folder(library: &Library, owner: Owner, id: Uuid) -> CommandResult<PhotoInfo> {
    let photo = library.content(owner, id)?.ok_or(LibraryError::NotFound)?;
    let place = library.place(owner, id)?;
    let here = place.as_ref().is_some_and(|(_, here)| *here);
    let taken = photo.taken;
    let (day, clock) = told(
        taken.map(|taken| taken.local_ms),
        taken.is_some_and(|taken| taken.day_only),
    );
    Ok(PhotoInfo {
        day,
        clock,
        tour: None,
        here,
        folder_here: here || library.is_folder_there(owner, id)?,
        path: place.map(|(path, _)| path.to_string_lossy().into_owned()),
        label: photo.label.map(to_tour).map(LabelView::from),
    })
}

impl Photos {
    /// `not_found` for photos of others, too.
    pub fn info(
        &self,
        app: &App,
        id: Uuid,
        tour: bool,
        zone: &TimeZone,
    ) -> CommandResult<PhotoInfo> {
        let (scope, _) = app.photo_changes();
        let owner = owner_of(scope)?;
        let info = match tour {
            true => of_tour(app, id, zone)?,
            false => of_folder(self.library()?, owner, id)?,
        };
        // Neither for the last account nor of the next one.
        match app.photo_changes().0 == scope {
            true => Ok(info),
            false => Err(LibraryError::NotFound.into()),
        }
    }

    /// Has `reveal` show the file of a photo of a folder. Codes: `not_found`,
    /// `file_away` if it is not there now, `file_manager` if that fails.
    pub fn show_file<E>(
        &self,
        app: &App,
        id: Uuid,
        reveal: impl FnOnce(&Path) -> Result<(), E>,
    ) -> CommandResult<()> {
        let owner = owner_of(app.photo_changes().0)?;
        let place = self.library()?.place(owner, id)?;
        let (path, here) = place.ok_or(LibraryError::NotFound)?;
        if !here {
            return Err(CommandError::new("file_away", "the file is not there now"));
        }
        // Why it failed could name the file.
        reveal(&path).map_err(|_| CommandError::new("file_manager", "no file manager answered"))
    }
}
