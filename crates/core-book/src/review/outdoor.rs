//! Days outdoors nobody recorded, found by what is on the photos.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use time::Date;
use uuid::Uuid;

use super::home::{is_away, metres};
use super::pieces::in_time;
use super::town::{Mostly, Sights};
use super::words::{Dictionary, Meaning, NO_MEANING, Sense, is_record};
use super::{DayKind, PhotoFrom, ReviewInput, ReviewPhoto};
use crate::calendar::has_clock;

/// So many photos of a day have to sound like it.
const ENOUGH: usize = 3;
/// What was taken so long before and after them belongs to the day, and so near.
const AROUND_MS: i64 = 90 * 60 * 1000;
const AROUND_M: f64 = 25_000.0;

/// Days outdoors without a recording, each with its photos, both in the order of time.
/// A day with a recording may be one as well: that hides only what was taken on it.
pub(super) fn outdoor_days(
    input: &ReviewInput,
    home: Option<[f64; 2]>,
) -> Vec<(Date, DayKind, Vec<Uuid>)> {
    let mut days: BTreeMap<Date, Vec<Heard>> = BTreeMap::new();
    let free = input.photos.iter().filter(|p| p.from == PhotoFrom::None);
    let mut dictionary = Dictionary::default();
    let mut sights = Sights::default();
    for photo in free {
        let is_record = is_record(photo);
        let heard = Heard {
            photo,
            means: match is_record {
                true => NO_MEANING,
                false => dictionary.meaning(&photo.words),
            },
            is_record,
            away: photo.place.map(|place| is_away(home, place)),
        };
        days.entry(photo.offer.taken.date())
            .or_default()
            .push(heard);
    }
    let days = days.into_iter().filter_map(|(date, mut photos)| {
        photos.sort_by_key(|heard| in_time(heard.photo));
        hear_lifts(&mut photos);
        let (kind, photos) = day_outdoors(&photos, &mut sights)?;
        Some((date, kind, photos))
    });
    days.collect()
}

struct Heard<'a> {
    photo: &'a ReviewPhoto,
    means: Meaning,
    /// It tells nothing of the day, whatever its words are.
    is_record: bool,
    /// `None`: nobody knows where it was taken.
    away: Option<bool>,
}

impl Heard<'_> {
    /// Whether the user says so of all in its folder.
    fn is_marked(&self) -> bool {
        self.photo.always_outdoor && !self.is_record
    }

    fn is_sure(&self) -> bool {
        matches!(self.means.sense, Sense::Outdoors(_))
    }

    /// Whether it helps to make a day one outdoors. At home it does not.
    fn counts(&self) -> bool {
        self.means.sense != Sense::Nothing && self.away != Some(false)
    }
}

/// On a day with snow or skiing a lift or a piste is a sign of skiing, too.
fn hear_lifts(photos: &mut [Heard]) {
    let ski = Sense::Outdoors(DayKind::Ski);
    let mut away = photos.iter().filter(|heard| heard.away != Some(false));
    if away.any(|heard| heard.means.sense == ski || heard.means.snow) {
        let lifts = photos.iter_mut().filter(|heard| heard.means.lift);
        lifts.for_each(|heard| heard.means.sense = ski);
    }
}

/// The kind of a day and its photos, which are in the order of time.
fn day_outdoors<'a>(photos: &[Heard<'a>], sights: &mut Sights<'a>) -> Option<(DayKind, Vec<Uuid>)> {
    let made_by: Vec<&Heard> = match is_outdoors(photos) {
        true => photos.iter().filter(|heard| heard.counts()).collect(),
        false => Vec::new(),
    };
    let there = There::of(&made_by);
    let makes_it = |heard: &Heard| heard.is_marked() || (!made_by.is_empty() && heard.counts());
    let kinds = photos.iter().filter(|heard| makes_it(heard));
    let kinds = kinds.filter_map(|heard| match heard.means.sense {
        Sense::Outdoors(kind) => Some(kind),
        _ => None,
    });
    let kind = kinds.min_by_key(|kind| kind.rank());
    let mut kind = kind.unwrap_or(DayKind::Outdoors);
    let photos = photos.iter();
    let photos = photos.filter(|h| makes_it(h) || there.as_ref().is_some_and(|t| t.has(h)));
    let mut photos: Vec<&Heard> = photos.collect();
    if kind == DayKind::Mountains {
        // There are hills behind many a town, and mountains by the sea.
        let telling = photos.iter().filter(|heard| !heard.is_record);
        match sights.mostly(telling.map(|heard| heard.photo.words.as_slice())) {
            Mostly::Neither => {}
            Mostly::Walk => kind = DayKind::Outdoors,
            Mostly::Town => {
                kind = DayKind::Outdoors;
                photos.retain(|heard| heard.is_marked());
            }
        }
    }
    let photos: Vec<Uuid> = photos.iter().map(|heard| heard.photo.offer.id).collect();
    (!photos.is_empty()).then_some((kind, photos))
}

/// Whether enough of the photos sound like it, and not all that know their place were
/// taken at home.
fn is_outdoors(photos: &[Heard]) -> bool {
    let sure = || photos.iter().filter(|heard| heard.is_sure());
    let at_home = sure().any(|heard| heard.away == Some(false));
    let away = sure().any(|heard| heard.away == Some(true));
    (away || !at_home)
        && sure().any(Heard::counts)
        && photos.iter().filter(|heard| heard.counts()).count() >= ENOUGH
}

/// Where and when the photos were taken that make a day one outdoors.
struct There {
    /// From the first to the last, with what is before and after; `None` if no time is
    /// known.
    then: Option<RangeInclusive<i64>>,
    places: Vec<[f64; 2]>,
}

impl There {
    fn of(photos: &[&Heard]) -> Option<There> {
        let times = photos.iter().map(|heard| heard.photo.offer.taken);
        let times: Vec<i64> = times.filter(|t| has_clock(*t)).map(|t| t.0).collect();
        let ends = times.iter().min().zip(times.iter().max());
        let then = ends.map(|(first, last)| first - AROUND_MS..=last + AROUND_MS);
        let places = photos.iter().filter_map(|heard| heard.photo.place);
        (!photos.is_empty()).then(|| There {
            then,
            places: places.collect(),
        })
    }

    /// Whether another photo of the day belongs to it. Time or place has to say so, and
    /// neither may speak against it. What was taken at home is no part of it.
    fn has(&self, heard: &Heard) -> bool {
        let taken = heard.photo.offer.taken;
        let then = self.then.as_ref().filter(|_| has_clock(taken));
        let then = then.map(|then| then.contains(&taken.0));
        let place = heard.photo.place.filter(|_| !self.places.is_empty());
        let mut places = self.places.iter();
        let near = place.map(|place| places.any(|other| metres(place, *other) <= AROUND_M));
        let says = [then, near];
        heard.away != Some(false) && says.contains(&Some(true)) && !says.contains(&Some(false))
    }
}

#[cfg(test)]
mod tests;
