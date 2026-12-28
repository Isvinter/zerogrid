//! Finding photos by what they show. No model is asked, and no error says what
//! was looked for.

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::RangeInclusive;

use core_app::{App, PhotoRange};
use core_book::{Description, Search, Shows};
use core_storage::{PhotoLabel, TourHead};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};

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
#[derive(PartialEq, Serialize)]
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

/// The photos of the open account that fit; without words and `shows`, all
/// that have a label.
pub fn find(app: &App, text: &str, shows: Option<&str>, within: &Within) -> CommandResult<Found> {
    let shows = shows.map(str::parse::<Shows>).transpose();
    let shows = shows.map_err(|e| CommandError::new("invalid", e.to_string()))?;
    let search = Search::new(text, shows);
    let photos = app.photos_by_label(within.range())?;
    let mut hits = Vec::new();
    for photo in photos.labelled {
        if search.fits(&described(photo.label)) {
            hits.push((photo.media, photo.track, photo.time_ms));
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
    Ok(Found {
        found: found.collect(),
        unlabelled: photos.unlabelled.len(),
    })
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
