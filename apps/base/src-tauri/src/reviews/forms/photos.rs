//! The photos of one row of the list. The page asks for them when it unfolds the row: with
//! every answer to a change those of all rows would be thousands.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};

use core_book::LocalTime;
use core_book::review::{At, Outline, OutlineDay, PhotoFrom, ReviewInput, ReviewPhoto};
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use crate::library::Hit;

/// A row of the list that can have photos.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowAt {
    /// The one at this place of [`Outline::left_out`].
    LeftOut(usize),
    #[serde(untagged)]
    Listed(At),
}

#[derive(Serialize)]
pub struct DayPhoto {
    #[serde(flatten)]
    pub(in crate::reviews) hit: Hit,
    /// "2027-08-03"
    day: Date,
    /// "14:05"; `None` if only the day is known.
    clock: Option<String>,
}

/// Without the time, which is private.
impl fmt::Debug for DayPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut told = f.debug_struct("DayPhoto");
        told.field("hit", &self.hit).finish_non_exhaustive()
    }
}

impl DayPhoto {
    /// `hit`: where its picture is.
    pub(in crate::reviews) fn of(photo: &ReviewPhoto, hit: Hit) -> DayPhoto {
        let taken = photo.offer.taken;
        DayPhoto {
            hit,
            day: taken.date(),
            clock: clock_of(taken),
        }
    }
}

/// Midnight stands for a day alone.
fn clock_of(taken: LocalTime) -> Option<String> {
    const DAY_MS: i64 = 24 * 60 * 60 * 1000;
    (taken.0.rem_euclid(DAY_MS) != 0).then(|| taken.clock())
}

/// Those of a row that are there, in their order. `None`: there is no such row.
pub(in crate::reviews) fn photos_at<'a>(
    row: RowAt,
    outline: &Outline,
    input: &'a ReviewInput,
) -> Option<Vec<&'a ReviewPhoto>> {
    let on = |days: &[OutlineDay], date| {
        let day = days.iter().find(|day| day.date == date)?;
        Some(day.photos.clone())
    };
    let photos = match row {
        RowAt::Listed(At::Day { chapter, date }) => {
            let mut chapters = outline.chapters.iter();
            on(&chapters.find(|one| one.id == chapter)?.days, date)?
        }
        RowAt::Listed(At::Loose(date)) => on(&outline.loose, date)?,
        RowAt::Listed(At::Between(id)) => {
            outline.between.contains(&id).then_some(())?;
            let mut photos = photos_in_between(outline, &input.with_recordings_away());
            photos.remove(&id).unwrap_or_default()
        }
        RowAt::LeftOut(at) => outline.left_out.get(at)?.day.photos.clone(),
    };
    let there = input.photos.iter().map(|photo| (photo.offer.id, photo));
    let there: HashMap<Uuid, &ReviewPhoto> = there.collect();
    let photos = photos.iter().filter_map(|id| there.get(id).copied());
    Some(photos.collect())
}

/// Those of each recording that are nowhere else in the list. `all`: also with the
/// recordings that are away.
pub(super) fn photos_in_between(outline: &Outline, all: &ReviewInput) -> HashMap<Uuid, Vec<Uuid>> {
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let days = days.chain(&outline.loose).chain(left_out);
    let elsewhere: HashSet<&Uuid> = days.flat_map(|day| &day.photos).collect();
    let mut photos: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for photo in &all.photos {
        if let PhotoFrom::Tour(id) | PhotoFrom::Flight(id) = photo.from
            && !elsewhere.contains(&photo.offer.id)
        {
            photos.entry(id).or_default().push(photo.offer.id);
        }
    }
    photos
}

/// Another one whenever these are other photos, or in another order; empty without any.
/// The same after a restart of Base, but it is not stored.
pub(super) fn key_of(photos: &[Uuid]) -> String {
    if photos.is_empty() {
        return String::new();
    }
    let mut hasher = DefaultHasher::new();
    photos.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_of_the_first_minute_of_a_day_has_a_time() {
        let clock = |seconds: i64| clock_of(LocalTime(seconds * 1000));
        assert_eq!(clock(0), None);
        assert_eq!(clock(30).as_deref(), Some("00:00"));
        assert_eq!(clock(-60).as_deref(), Some("23:59"));
    }
}
