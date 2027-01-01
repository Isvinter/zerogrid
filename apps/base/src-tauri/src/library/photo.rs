//! What the large view says of a photo, and its file in the file manager.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::Path;

use core_app::App;
use jiff::tz::TimeZone;
use photo_library::{LibraryError, Owner};
use serde::Serialize;
use uuid::Uuid;

use super::Photos;
use super::find::{Hit, civil_of, local_of};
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
    /// The names of who is on it for sure, in their order.
    pub people: Vec<String>,
}

/// Day and time of day of a local time.
fn told(local_ms: Option<i64>, day_only: bool) -> (Option<String>, Option<String>) {
    let Some(time) = local_ms.and_then(civil_of) else {
        return (None, None);
    };
    let clock = (!day_only).then(|| time.strftime("%H:%M").to_string());
    (Some(time.date().to_string()), clock)
}

fn of_tour(
    app: &App,
    photos: &Photos,
    owner: Owner,
    id: Uuid,
    zone: &TimeZone,
) -> CommandResult<PhotoInfo> {
    let (photo, here) = app.tour_photo(id)?;
    let (day, clock) = told(photo.time_ms.and_then(|ms| local_of(ms, zone)), false);
    let head = app.tour_heads(&HashSet::from([photo.track]))?;
    let name = head.into_values().next().and_then(|head| head.name);
    // As a search has it: a label of the same content in a folder holds too.
    // Without the library there is still the tour.
    let label = match (photo.label, photos.library().ok()) {
        (None, Some(library)) => {
            let twin = library.twin_of(owner, id)?;
            twin.and_then(|twin| twin.label).map(to_tour)
        }
        (label, _) => label,
    };
    Ok(PhotoInfo {
        day,
        clock,
        tour: Some((photo.track, name)),
        path: None,
        here,
        folder_here: true,
        label: label.map(LabelView::from),
        people: photos.names_in_tour(owner, id)?,
    })
}

fn of_folder(photos: &Photos, owner: Owner, id: Uuid) -> CommandResult<PhotoInfo> {
    let library = photos.library()?;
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
        people: photos.names_on(owner, &photo.print),
    })
}

impl Photos {
    /// The names of who is on a photo with this content for sure, in their order.
    fn names_on(&self, owner: Owner, print: &[u8; 32]) -> Vec<String> {
        let who = self.faces.who(owner);
        let known = who.iter().flat_map(|who| who.names().on(print));
        known.map(|person| person.name.clone()).collect()
    }

    /// As [`Photos::names_on`], for a photo of a tour. If nobody is known, nothing is
    /// read for it. The caller sees to it that the account does not change.
    pub fn names_in_tour(&self, owner: Owner, media: Uuid) -> CommandResult<Vec<String>> {
        let who = self.faces.who(owner);
        if who.is_none_or(|who| who.names().is_empty()) {
            return Ok(Vec::new());
        }
        let known = self.library()?.tour_print(owner, media)?;
        Ok(known.map_or_else(Vec::new, |known| self.names_on(owner, &known.print)))
    }

    /// Where the picture of a photo of a review is. That names a content once, by a photo of a
    /// tour if it is one, and the file of that one may be gone: then it is that of another
    /// photo with the same content. The caller sees to it that the account does not change.
    pub fn picture_of(&self, app: &App, owner: Owner, id: Uuid) -> CommandResult<Hit> {
        let of_tour = |id| Hit { id, tour: true };
        let is_here = |id: &Uuid| app.photo_file(*id).is_some();
        if is_here(&id) {
            return Ok(of_tour(id));
        }
        let library = self.library()?;
        let found = match library.content(owner, id)? {
            Some(content) => Some(content),
            None => library.twin_of(owner, id)?,
        };
        if let Some(content) = found {
            return Ok(Hit {
                id: content.id,
                tour: false,
            });
        }
        let print = library.tour_print(owner, id)?.map(|known| known.print);
        let others = print.map(|print| library.tours_with(owner, &print));
        let others = others.transpose()?.unwrap_or_default();
        Ok(of_tour(others.into_iter().find(is_here).unwrap_or(id)))
    }

    /// `not_found` for photos of others, too.
    pub fn info(
        &self,
        app: &App,
        id: Uuid,
        tour: bool,
        zone: &TimeZone,
    ) -> CommandResult<PhotoInfo> {
        self.info_while(app, id, tour, zone, || {})
    }

    /// With what happens `meanwhile`, for tests.
    fn info_while(
        &self,
        app: &App,
        id: Uuid,
        tour: bool,
        zone: &TimeZone,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<PhotoInfo> {
        let (scope, _) = app.photo_changes();
        let owner = owner_of(scope)?;
        let info = match tour {
            true => of_tour(app, self, owner, id, zone)?,
            false => of_folder(self, owner, id)?,
        };
        meanwhile();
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
        self.show_file_while(app, id, reveal, || {})
    }

    /// With what happens `meanwhile`, for tests.
    fn show_file_while<E>(
        &self,
        app: &App,
        id: Uuid,
        reveal: impl FnOnce(&Path) -> Result<(), E>,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<()> {
        let (scope, _) = app.photo_changes();
        let owner = owner_of(scope)?;
        let place = self.library()?.place(owner, id)?;
        let (path, here) = place.ok_or(LibraryError::NotFound)?;
        if !here {
            return Err(CommandError::new("file_away", "the file is not there now"));
        }
        meanwhile();
        // Looking at the disk may have taken long.
        if app.photo_changes().0 != scope {
            return Err(LibraryError::NotFound.into());
        }
        // Why it failed could name the file.
        reveal(&path).map_err(|_| CommandError::new("file_manager", "no file manager answered"))
    }
}
