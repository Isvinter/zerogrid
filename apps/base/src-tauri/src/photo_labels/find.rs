//! Finding photos of tours by what they show and who is on them. No model is asked, and
//! no error says what was looked for.

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::Arc;

use core_app::{App, PhotoRange};
use core_book::{Description, Search, Shows};
use core_storage::{PhotoLabel, Scope, TourHead};
use photo_library::{LibraryError, TourPrint};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::faces::{Known, Who};
use crate::library::Photos;

/// The times the page can show, as `isUsable` in `tour-filter.ts`: the years 1
/// to 9999, a day less at both ends.
pub const USABLE_MS: RangeInclusive<i64> = -62_135_510_400_000..=253_402_128_000_000;

/// Where to look: `"all"`, `{"tours": […]}` or `{"photos": […]}`.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Within {
    All,
    Tours(Vec<Uuid>),
    Photos(Vec<Uuid>),
}

impl Within {
    fn range(&self) -> PhotoRange<'_> {
        match self {
            Within::All => PhotoRange::All,
            Within::Tours(tours) => PhotoRange::Tours(tours),
            Within::Photos(photos) => PhotoRange::Photos(photos),
        }
    }
}

#[derive(Serialize)]
pub struct Found {
    /// The newest tour first, as in the list of tours, and by time within it.
    pub found: Vec<FoundPhoto>,
    /// How many of those looked among have no label yet, but could get one.
    pub unlabelled: usize,
}

#[derive(Serialize)]
pub struct FoundPhoto {
    pub media: Uuid,
    pub tour: Uuid,
    pub tour_name: Option<String>,
    pub time_ms: Option<i64>,
}

/// What the page shows of a label. Without `Debug`: the words are private.
#[derive(Serialize)]
pub struct LabelView {
    shows: String,
    people: u32,
    words: Vec<String>,
    sentence: String,
}

impl From<PhotoLabel> for LabelView {
    fn from(label: PhotoLabel) -> Self {
        LabelView {
            shows: label.kind,
            people: label.people,
            words: label.words,
            sentence: label.sentence,
        }
    }
}

/// What the page shows at a photo of a tour. Without `Debug`: it is private.
#[derive(Serialize)]
pub struct PhotoSays {
    pub label: Option<LabelView>,
    /// The names of who is on it for sure, in their order.
    pub people: Vec<String>,
}

/// `not_found` also if the account changed meanwhile.
pub fn says(app: &App, photos: &Photos, media: Uuid) -> CommandResult<PhotoSays> {
    says_while(app, photos, media, || {})
}

/// With what happens `meanwhile`, for tests.
fn says_while(
    app: &App,
    photos: &Photos,
    media: Uuid,
    meanwhile: impl FnOnce(),
) -> CommandResult<PhotoSays> {
    let (scope, _) = app.photo_changes();
    let label = app.photo_label(media)?.map(LabelView::from);
    let people = photos.names_in_tour(owner_of(scope)?, media)?;
    meanwhile();
    match app.photo_changes().0 == scope {
        true => Ok(PhotoSays { label, people }),
        false => Err(LibraryError::NotFound.into()),
    }
}

/// Who is on the photos of tours.
struct OnPhotos {
    who: Arc<Who>,
    prints: HashMap<Uuid, TourPrint>,
}

impl OnPhotos {
    /// `None` if nobody is known: then nothing is read for it.
    fn read(photos: &Photos, scope: Scope) -> CommandResult<Option<OnPhotos>> {
        let who = owner_of(scope).ok().and_then(|owner| {
            let who = photos.faces.who(owner)?;
            (!who.names().is_empty()).then_some((owner, who))
        });
        let Some((owner, who)) = who else {
            return Ok(None);
        };
        let prints = photos.library()?.tour_prints(owner)?;
        Ok(Some(OnPhotos { who, prints }))
    }

    fn on(&self, photo: Uuid) -> Vec<&Known> {
        let known = self.prints.get(&photo).into_iter();
        known
            .flat_map(|known| self.who.names().on(&known.print))
            .collect()
    }
}

/// The photos of the open account that fit, each word by what they show or by the name
/// of who is on them; without words and `shows`, all that have a label. `busy` if the
/// account changed meanwhile.
pub fn find(
    app: &App,
    photos: &Photos,
    text: &str,
    shows: Option<&str>,
    within: &Within,
) -> CommandResult<Found> {
    find_while(app, photos, text, shows, within, || {})
}

/// With what happens `meanwhile`, for tests.
fn find_while(
    app: &App,
    photos: &Photos,
    text: &str,
    shows: Option<&str>,
    within: &Within,
    meanwhile: impl FnOnce(),
) -> CommandResult<Found> {
    let shows = shows.map(str::parse::<Shows>).transpose();
    let shows = shows.map_err(|e| CommandError::new("invalid", e.to_string()))?;
    let search = Search::new(text, shows);
    let (scope, _) = app.photo_changes();
    let people = match search.takes_all() {
        true => None,
        false => OnPhotos::read(photos, scope)?,
    };
    let on = |photo| {
        let people = people.as_ref();
        people.map_or_else(Vec::new, |people| people.on(photo))
    };
    let photos = app.photos_by_label(within.range())?;
    let mut hits = Vec::new();
    for photo in photos.labelled {
        if search.fits_with(Some(&described(photo.label)), &on(photo.media)) {
            hits.push((photo.media, photo.track, photo.time_ms));
        }
    }
    if people.is_some() {
        let mut named = photos.unlabelled.clone();
        named.retain(|photo| search.fits_with(None, &on(*photo)));
        if !named.is_empty() {
            // Among the others, in the order of all.
            let fit: HashSet<Uuid> = hits.iter().map(|&(photo, ..)| photo).chain(named).collect();
            let all = app.tour_photos()?.photos.into_iter();
            hits = all
                .filter(|(photo, _)| fit.contains(&photo.media))
                .map(|(photo, _)| (photo.media, photo.track, photo.time_ms))
                .collect();
        }
    }
    let tours: HashSet<Uuid> = hits.iter().map(|&(_, tour, _)| tour).collect();
    let heads = app.tour_heads(&tours)?;
    // A tour that cannot be read could not be opened either.
    hits.retain(|(_, tour, _)| heads.contains_key(tour));
    // Stable: within a tour the photos are in order already.
    hits.sort_by_key(|(_, tour, _)| Reverse(heads.get(tour).map(begin_of)));
    let found = hits.into_iter().map(|(media, tour, time_ms)| FoundPhoto {
        media,
        tour,
        tour_name: heads.get(&tour).and_then(|head| head.name.clone()),
        time_ms,
    });
    let found = Found {
        found: found.collect(),
        unlabelled: photos.unlabelled.len(),
    };
    meanwhile();
    // The names are of the account the search began with.
    if people.is_some() && app.photo_changes().0 != scope {
        return Err(CommandError::new("busy", "the account changed meanwhile"));
    }
    Ok(found)
}

pub fn described(label: PhotoLabel) -> Description {
    Description {
        // A kind of a newer version of Base.
        shows: label.kind.parse().unwrap_or(Shows::Other),
        people: label.people,
        words: label.words,
        sentence: label.sentence,
    }
}

/// As `beginOf` in `tour-filter.ts`, which sorts the list of tours.
fn begin_of(tour: &TourHead) -> i64 {
    let times = tour.started_at_ms.into_iter().chain([tour.created_at_ms]);
    let mut usable = times.filter(|ms| USABLE_MS.contains(ms));
    usable.next().unwrap_or(0)
}
