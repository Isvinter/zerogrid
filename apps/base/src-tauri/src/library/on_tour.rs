//! Which photos of the folders were taken on a tour. That is worked out whenever a
//! tour is opened: nothing of it is stored, and no file of a folder is read or looked
//! for. Photos that tours and flights have themselves are read if nobody knows their
//! content yet, each once while Base runs.

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::{MutexGuard, PoisonError};

use core_app::App;
use core_storage::PhotoContent;
use jiff::tz::{AmbiguousOffset, TimeZone};
use photo_library::{Library, Owner, TourPrint};
use serde::Serialize;
use uuid::Uuid;

use super::Photos;
use super::find::{All, Photo, civil_of, local_of};
use crate::books::owner_of;
use crate::error::CommandResult;

const MINUTE_MS: i64 = 60_000;
/// How long before the begin or after the end a photo was taken at most, if it does
/// not say where.
const UNPLACED_MS: i64 = 15 * MINUTE_MS;
/// The same for one near the line. It covers countries where the clock differs by an
/// hour.
const PLACED_MS: i64 = 90 * MINUTE_MS;
/// How far from the line that is at most.
const NEAR_M: f64 = 1000.0;
/// More than any clock is ever set back.
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// More than the clocks of any two countries differ: of the same photo, one time may
/// be by the zone it names, and the other by the one of this computer.
const ABROAD_MS: i64 = 2 * DAY_MS;

/// A photo of a folder on a tour. Without `Debug`: it is private.
#[derive(Serialize)]
pub struct FolderPhoto {
    pub id: Uuid,
    pub time_ms: i64,
    /// Where it was taken, else where the tour was at that time.
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// Index of the section of the tour.
    pub section: Option<usize>,
}

/// When a clock in this zone shows a local time: twice in the hour after it was set
/// back, the earlier one first. An hour that is left out is what a clock shows that
/// was not set yet.
fn moments(local_ms: i64, zone: &TimeZone) -> impl Iterator<Item = i64> {
    let offsets = civil_of(local_ms).map(|time| match zone.to_ambiguous_timestamp(time).offset() {
        AmbiguousOffset::Unambiguous { offset } => (offset, None),
        AmbiguousOffset::Gap { before, .. } => (before, None),
        AmbiguousOffset::Fold { before, after } => (before, Some(after)),
    });
    let offsets = offsets.into_iter().flat_map(|(one, two)| [Some(one), two]);
    offsets
        .flatten()
        .map(move |offset| local_ms - i64::from(offset.seconds()) * 1000)
}

/// The photos of the folders that fit by their time, with that in UTC.
fn in_time<'a>(
    all: &'a All,
    (begin, end): (i64, i64),
    zone: &'a TimeZone,
) -> impl Iterator<Item = (&'a Photo, i64)> {
    let local = |photo: &Photo| photo.when.as_ref().map(|when| when.local_ms);
    let first = local_of(begin.saturating_sub(PLACED_MS), zone);
    let last = local_of(end.saturating_add(PLACED_MS), zone);
    // The newest is the first. A clock that is set back shows less than before, so
    // there is a day more at both ends; what counts is asked below.
    let around = first.zip(last).map_or(&[][..], |(first, last)| {
        let of = &all.photos;
        let from = of.partition_point(|photo| local(photo) > Some(last + DAY_MS));
        let to = of.partition_point(|photo| local(photo) >= Some(first - DAY_MS));
        &of[from..to.max(from)]
    });
    let around = around.iter();
    let around = around.filter(|photo| !photo.hit.tour && !photo.day_only && !photo.in_tour);
    around.filter_map(move |photo| {
        let most = match photo.place {
            Some(_) => PLACED_MS,
            None => UNPLACED_MS,
        };
        let fits = |ms: &i64| (begin - most..=end + most).contains(ms);
        let time_ms = moments(local(photo)?, zone).find(fits)?;
        Some((photo, time_ms))
    })
}

impl Photos {
    pub(super) fn own_prints(&self) -> MutexGuard<'_, HashMap<Uuid, TourPrint>> {
        let prints = self.own_prints.lock();
        prints.unwrap_or_else(PoisonError::into_inner)
    }

    /// The contents of the photos of all tours and flights around this time, and of all
    /// of `track`. `All` knows those of tours that were read; those of flights never
    /// are.
    fn prints_around(
        &self,
        app: &App,
        library: &Library,
        owner: Owner,
        track: Uuid,
        time_ms: RangeInclusive<i64>,
    ) -> CommandResult<HashSet<[u8; 32]>> {
        let mut prints = HashSet::new();
        for PhotoContent { media, sha256 } in app.photos_around(track, time_ms)? {
            if let Some(print) = sha256 {
                prints.insert(print);
                continue;
            }
            let kept = self.own_prints().get(&media).copied();
            let known = match kept {
                Some(_) => kept,
                None => library.tour_print(owner, media)?,
            };
            // Without the file, what is known of it holds.
            let Some(file) = app.photo_file(media) else {
                prints.extend(known.map(|known| known.print));
                continue;
            };
            let print = match known.filter(|known| known.is_of(&file)) {
                Some(known) => known,
                // One that cannot be read hides nothing, and is tried again the next
                // time: better a photo twice than none, or no answer.
                None => match TourPrint::read(&file) {
                    Some(read) => read,
                    None => continue,
                },
            };
            self.own_prints().insert(media, print);
            prints.insert(print.print);
        }
        Ok(prints)
    }

    /// The photos of the folders that were taken on this tour, by time. None without
    /// a library or an account. `busy` if the account changed meanwhile.
    pub fn on_tour(
        &self,
        app: &App,
        track: Uuid,
        zone: &TimeZone,
    ) -> CommandResult<Vec<FolderPhoto>> {
        self.on_tour_while(app, track, zone, || {})
    }

    /// With what happens `meanwhile`, for tests.
    fn on_tour_while(
        &self,
        app: &App,
        track: Uuid,
        zone: &TimeZone,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Vec<FolderPhoto>> {
        let Ok(owner) = owner_of(app.photo_changes().0) else {
            return Ok(Vec::new());
        };
        let path = app.tour_path(track)?;
        let Ok(library) = self.library() else {
            return Ok(Vec::new());
        };
        if path.span().is_none() || library.counts(owner)?.0 == 0 {
            return Ok(Vec::new());
        }
        let all = self.all_of(app, owner, zone)?;
        let near = |photo: &Photo| match photo.place {
            Some([lat, lon]) => path.is_near(lat, lon, NEAR_M),
            None => true,
        };
        // Those of two stretches are more than a day apart, so no photo fits both.
        let mut photos: Vec<_> = path
            .stretches()
            .flat_map(|stretch| in_time(&all, stretch, zone))
            .filter(|(photo, _)| near(photo))
            .collect();
        let times = || photos.iter().map(|(_, time_ms)| *time_ms);
        if let Some((first, last)) = times().min().zip(times().max()) {
            let around = first - ABROAD_MS..=last + ABROAD_MS;
            let known = self.prints_around(app, library, owner, track, around)?;
            photos.retain(|(photo, _)| photo.print.is_none_or(|print| !known.contains(&print)));
        }
        photos.sort_unstable_by_key(|(photo, time_ms)| (*time_ms, photo.hit.id));
        let photos = photos.into_iter().map(|(photo, time_ms)| {
            let place = photo.place.map(|[lat, lon]| (lat, lon));
            let place = place.or_else(|| path.position_at(time_ms));
            FolderPhoto {
                id: photo.hit.id,
                time_ms,
                lat: place.map(|(lat, _)| lat),
                lon: place.map(|(_, lon)| lon),
                section: path.section_at(time_ms),
            }
        });
        let photos = photos.collect();
        meanwhile();
        self.is_still_of(app, &all)?;
        Ok(photos)
    }
}
