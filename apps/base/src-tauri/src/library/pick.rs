//! Photos for a calendar that is made already: those of one month, and a single one
//! that was found.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use core_app::App;
use core_book::calendar::{FoundPhoto, Period, Sources};
use core_book::when::LocalTime;
use jiff::tz::TimeZone;
use uuid::Uuid;

use super::Photos;
use super::find::{All, Hit};
use super::offers::{days_of, faces_of, is_chosen, is_from, taken_in};
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};

/// The photos of a month, of any year.
#[derive(Debug, Default)]
pub struct OfMonth {
    /// The oldest first.
    pub photos: Vec<(Hit, LocalTime)>,
    /// Folders they are to be from that are not connected.
    pub away: Vec<Uuid>,
}

impl Photos {
    /// Those with a file, as [`Photos::offers`] has them. `of`: the account, and what
    /// they are to be from. `busy` if another account is open.
    pub fn of_month(
        &self,
        app: &App,
        of: (Option<Uuid>, &Sources, &Period),
        month: u8,
        zone: &TimeZone,
        now_ms: i64,
    ) -> CommandResult<OfMonth> {
        let (owner, sources, period) = of;
        let all = self.all_of(app, owner, zone)?;
        let reachable = self.library()?.reachable(owner)?;
        let days = days_of(period, zone, now_ms);
        // They are there the newest first.
        let photos = all.photos.iter().rev().filter_map(|photo| {
            let is_of_month = photo.when.as_ref()?.month == month;
            let taken = taken_in(photo, days.as_ref()).filter(|_| is_of_month)?;
            let is_here = photo.file.is_some() || reachable.files.contains_key(&photo.hit.id);
            (is_here && is_from(photo, sources)).then_some((photo.hit, taken))
        });
        let photos = photos.collect();
        let away = reachable.away.into_iter();
        let away = away.filter(|folder| is_chosen(folder, sources)).collect();
        self.is_still_of(app, &all)?;
        Ok(OfMonth { photos, away })
    }

    /// Any photo of the account that can be found; `None` if its file is not here.
    /// `busy` if another account is open.
    pub fn found(
        &self,
        app: &App,
        owner: Option<Uuid>,
        id: Uuid,
        zone: &TimeZone,
    ) -> CommandResult<Option<FoundPhoto>> {
        let library = self.library()?;
        let all = self.all_of(app, owner, zone)?;
        let Some(photo) = all.photos.iter().find(|photo| photo.hit.id == id) else {
            return Ok(None);
        };
        let file = match photo.hit.tour {
            true => app.photo_file(id),
            false => library.file(owner, id)?,
        };
        let mut faces = match (photo.print, self.faces.who(owner)) {
            (None, _) => HashMap::new(),
            (Some(print), Some(who)) => {
                faces_of(who.faces.values().filter(|face| face.photo == print))
            }
            // Not worked out yet.
            (Some(print), None) => {
                let faces = library.face_places(owner)?;
                faces_of(faces.iter().filter(|face| face.photo == print))
            }
        };
        let faces = photo.print.and_then(|print| faces.remove(&print));
        self.is_still_of(app, &all)?;
        Ok(file.map(|file| FoundPhoto {
            id,
            file,
            taken: photo.when.as_ref().map(|when| LocalTime(when.local_ms)),
            faces: faces.unwrap_or_default(),
        }))
    }

    fn all_of(&self, app: &App, owner: Option<Uuid>, zone: &TimeZone) -> CommandResult<Arc<All>> {
        let all = self.all(app, zone)?;
        match owner_of(all.scope())? == owner {
            true => Ok(all),
            false => Err(CommandError::new("busy", "another account is open")),
        }
    }
}
