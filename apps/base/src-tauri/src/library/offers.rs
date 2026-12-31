//! The photos a calendar can be made of: with a date in its period, from the tours and
//! folders it is to be made from, and with a file that can be read now.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::RangeInclusive;

use core_app::App;
use core_book::calendar::{Offer, Period, Sources};
use core_book::is_no_photo;
use core_book::when::LocalTime;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use photo_library::FacePlace;
use uuid::Uuid;

use super::Photos;
use super::find::{Photo, civil_of};
use crate::books::owner_of;
use crate::error::CommandResult;
use crate::faces::{Names, Who};

#[derive(Debug, Default)]
pub struct Offers {
    pub photos: Vec<Offer>,
    /// Folders it is to be made from that are not connected.
    pub away: Vec<Uuid>,
    /// How many of the photos have no label.
    pub unlabelled: usize,
}

impl Photos {
    /// Those with a date in the period, each content once, with the persons that are
    /// on it for sure, as far as is known by now; without those that are none for any
    /// book. Opens no photo. `now_ms`: from when a number of months is counted back.
    /// `busy` if the account changed meanwhile.
    pub fn offers(
        &self,
        app: &App,
        sources: &Sources,
        period: &Period,
        zone: &TimeZone,
        now_ms: i64,
    ) -> CommandResult<Offers> {
        self.offers_while(app, sources, period, zone, now_ms, &|| {})
    }

    /// With what happens `meanwhile`, for tests.
    fn offers_while(
        &self,
        app: &App,
        sources: &Sources,
        period: &Period,
        zone: &TimeZone,
        now_ms: i64,
        meanwhile: &dyn Fn(),
    ) -> CommandResult<Offers> {
        let library = self.library()?;
        let all = self.all(app, zone)?;
        let owner = owner_of(all.scope())?;
        let mut reachable = library.reachable(owner)?;
        let who = self.faces.who(owner);
        let nobody = Names::default();
        let names = who.as_deref().map_or(&nobody, Who::names);
        let faces = match &who {
            Some(who) => faces_of(who.faces.values()),
            // Not worked out yet: then it is not known who they are.
            None => faces_of(&library.face_places(owner)?),
        };
        let days = days_of(period, zone, now_ms);
        let mut offers = Offers::default();
        for photo in all.photos.iter().filter(|photo| is_from(photo, sources)) {
            let Some(taken) = taken_in(photo, days.as_ref()) else {
                continue;
            };
            let file = match &photo.file {
                Some(file) => Some(self.data_dir.join(file)),
                None => reachable.files.remove(&photo.hit.id),
            };
            let Some(file) = file else { continue };
            let label = photo.label.as_ref();
            if label.is_some_and(|label| is_no_photo(&label.words)) {
                continue;
            }
            let print = photo.print.iter();
            let persons = print.clone().flat_map(|print| names.on(print));
            let faces = print.filter_map(|print| faces.get(print)).flatten();
            offers.unlabelled += usize::from(label.is_none());
            offers.photos.push(Offer {
                id: photo.hit.id,
                file,
                taken,
                persons: persons.map(|known| known.id).collect(),
                faces: faces.copied().collect(),
                people: label.map_or(0, |label| label.people),
                shows: label.map(|label| label.shows),
            });
        }
        let away = reachable.away.into_iter();
        offers.away = away.filter(|folder| is_chosen(folder, sources)).collect();
        meanwhile();
        self.is_still_of(app, &all)?;
        Ok(offers)
    }
}

pub(super) fn is_chosen(folder: &Uuid, sources: &Sources) -> bool {
    let chosen = sources.folders.as_ref();
    chosen.is_none_or(|chosen| chosen.contains(folder))
}

/// When it was taken, if that is on one of these days.
pub(super) fn taken_in(photo: &Photo, days: Option<&RangeInclusive<Date>>) -> Option<LocalTime> {
    let ms = photo.when.as_ref()?.local_ms;
    let is_in = days?.contains(&civil_of(ms)?.date());
    is_in.then_some(LocalTime(ms))
}

/// A photo of a tour that is in a folder too is of both.
pub(super) fn is_from(photo: &Photo, sources: &Sources) -> bool {
    let mut folders = photo.folders.iter();
    sources.tours && photo.hit.tour || folders.any(|folder| is_chosen(folder, sources))
}

/// Where the faces are on each photo, by its content. The largest first, and always in
/// the same order: the same photos are to make the same calendar.
pub(super) fn faces_of<'a>(
    faces: impl IntoIterator<Item = &'a FacePlace>,
) -> HashMap<[u8; 32], Vec<[f32; 4]>> {
    let mut faces: Vec<&FacePlace> = faces.into_iter().collect();
    let size = |face: &FacePlace| face.area[2] * face.area[3];
    faces.sort_unstable_by(|a, b| size(b).total_cmp(&size(a)).then(a.id.cmp(&b.id)));
    let mut on: HashMap<_, Vec<_>> = HashMap::new();
    for face in faces {
        on.entry(face.photo).or_default().push(face.area);
    }
    on
}

/// The first and the last day, as clocks here showed them. Months are counted back
/// from today, which is the last day: so a year has each day of the year once.
/// `None`: there is no such day.
pub(super) fn days_of(
    period: &Period,
    zone: &TimeZone,
    now_ms: i64,
) -> Option<RangeInclusive<Date>> {
    match *period {
        Period::All => Some(Date::MIN..=Date::MAX),
        Period::Months(months) => {
            let today = zone.to_datetime(Timestamp::from_millisecond(now_ms).ok()?);
            let today = today.date();
            let back = Span::new().try_months(months).ok();
            // Longer ago than any photo.
            let before = back.and_then(|back| today.checked_sub(back).ok());
            let before = before.unwrap_or(Date::MIN);
            Some(before.tomorrow().ok()?..=today)
        }
        Period::Years(first, last) => {
            let first = Date::new(first.try_into().ok()?, 1, 1).ok()?;
            Some(first..=Date::new(last.try_into().ok()?, 12, 31).ok()?)
        }
    }
}
