//! What there is to choose from, and how much each photo is worth.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use uuid::Uuid;

use super::Known;
use crate::calendar::shortlist::{has_clock, months, shows_people};
use crate::calendar::{Shot, Wanted};
use crate::describe::Shows;
use crate::model::Kind;
use crate::select::{Judgement, ranks, score, sharpness};
use crate::when::LocalTime;

// The weight of a photo, from 0 to 1: who is on it and how good it is.
/// How much of it is who is on it. The worst photo of people is worth more than
/// the best view; one of a chosen person as much as a far better one of others.
const WHO: f32 = 0.7;
const WANTED: f32 = 1.0;
const KNOWN: f32 = 0.65;
const PEOPLE: f32 = 0.55;
/// A view, or what nobody looked at yet, against odds and ends.
const VIEW: f32 = 0.1;

// How good a photo is, from 0 to 1.
/// How much of it is the mark of the model; the rest is measured.
const MARK: f32 = 0.8;
/// The place among the marks of a photo without one: the best were judged.
const UNJUDGED: f32 = 0.3;
/// Below this share of photos with marks, the marks say too little.
const JUDGED: f32 = 0.25;
/// From this place among the marks on a view is especially good.
const FINE: f32 = 0.85;

/// How much a person more counts when the best of a series is chosen: someone
/// may be recognised on one of the photos only.
const ONE_MORE: f32 = 0.1;
/// Photos much the same are a series if taken this close in time, or on one
/// day: a messenger drops the time of day of a copy.
const SERIES_MS: u64 = 10 * 60 * 1000;

/// If nobody is chosen, those count who are on photos of so many months;
/// others are most likely passers-by.
const RECURRING: usize = 3;
/// The most persons looked after: one bit each.
const PERSONS: usize = 64;

pub(super) struct Supply {
    /// In the order of their ids, of each series the best only.
    pub photos: Vec<Photo>,
    /// For each sheet, as places in `photos`, the best first.
    pub lists: [Vec<usize>; 12],
    /// The month of each sheet, from 0 to 11.
    pub months: [usize; 12],
    /// How many persons should be spread over the year.
    pub persons: usize,
    /// Whether the user chose them.
    pub chosen: bool,
}

pub(super) struct Photo {
    /// With the weight.
    pub shot: Shot,
    /// Without who is on it, from 0 to 1.
    pub quality: f32,
    pub taken: LocalTime,
    pub year: i32,
    /// From 0 to 11.
    pub month: usize,
    /// Those to be spread over the year, a bit each.
    pub persons: u64,
    /// An especially good view without people.
    pub fine_view: bool,
}

impl Photo {
    /// Whether the two were taken within a few minutes.
    pub fn same_moment(&self, other: &Photo) -> bool {
        has_clock(self.taken) && has_clock(other.taken) && close(self.taken, other.taken)
    }
}

impl Supply {
    pub fn new(known: &[Known], lists: &[Vec<Uuid>; 12], wanted: &Wanted) -> Supply {
        let mut known: Vec<&Known> = known
            .iter()
            .filter(|known| known.measured.width > 0 && known.measured.height > 0)
            .collect();
        known.sort_by_key(|known| known.offer.id);

        let persons = persons(&known, wanted);
        let photos = one_of_each_series(&known, rate(&known, &persons, wanted));
        let place = |id: &Uuid| {
            let found = photos.binary_search_by_key(id, |photo| photo.shot.id);
            found.ok()
        };
        let lists = std::array::from_fn(|sheet| {
            let mut list: Vec<usize> = lists[sheet].iter().filter_map(place).collect();
            list.sort_unstable();
            list.dedup();
            let weight = |&photo: &usize| photos[photo].shot.weight;
            // Stable, so of equal ones the lowest id stays first.
            list.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
            list
        });
        Supply {
            photos,
            lists,
            months: months(wanted),
            persons: persons.len(),
            chosen: !wanted.persons.is_empty(),
        }
    }
}

/// Those to be spread over the year: the chosen ones, or without a choice all
/// who are there again and again.
fn persons(known: &[&Known], wanted: &Wanted) -> Vec<Uuid> {
    if !wanted.persons.is_empty() {
        let chosen: BTreeSet<Uuid> = wanted.persons.iter().copied().collect();
        return chosen.into_iter().take(PERSONS).collect();
    }
    let mut months: BTreeMap<Uuid, BTreeSet<u8>> = BTreeMap::new();
    for known in known {
        for &person in &known.offer.persons {
            let month = known.offer.taken.date().month();
            months.entry(person).or_default().insert(month.into());
        }
    }
    let mut persons: Vec<(Uuid, usize)> = months
        .into_iter()
        .map(|(person, months)| (person, months.len()))
        .filter(|&(_, months)| months >= RECURRING)
        .collect();
    persons.sort_by_key(|&(person, months)| (std::cmp::Reverse(months), person));
    persons.truncate(PERSONS);
    persons.into_iter().map(|(person, _)| person).collect()
}

/// Weighs the photos, each against all others.
fn rate(known: &[&Known], persons: &[Uuid], wanted: &Wanted) -> Vec<Photo> {
    let sharpnesses: Vec<f32> = known.iter().map(|k| sharpness(&k.measured)).collect();
    let marks: HashMap<Uuid, Judgement> = known
        .iter()
        .filter_map(|known| Some((known.offer.id, known.mark?)))
        .collect();
    let mut ranks = ranks(&marks);
    if (ranks.len() as f32) < JUDGED * known.len() as f32 {
        ranks.clear();
    }

    let photo = |known: &&Known| {
        let Known {
            offer,
            measured,
            mark,
        } = known;
        let kind = mark.map(|mark| mark.kind);
        let people = shows_people(offer) || kind == Some(Kind::People);
        let view = match offer.shows {
            Some(shows) => matches!(shows, Shows::Landscape | Shows::Building),
            None => matches!(kind, None | Some(Kind::Landscape)),
        };
        let known_ones = &offer.persons;
        let who = if known_ones.is_empty() {
            match (people, view) {
                (true, _) => PEOPLE,
                (_, true) => VIEW,
                _ => 0.0,
            }
        } else if wanted.persons.is_empty() || known_ones.iter().any(|p| wanted.persons.contains(p))
        {
            WANTED
        } else {
            KNOWN
        };
        let rank = ranks.get(&offer.id).copied();
        let seen = score(measured, &sharpnesses);
        let quality = match ranks.is_empty() {
            true => seen,
            false => MARK * rank.unwrap_or(UNJUDGED) + (1.0 - MARK) * seen,
        };
        let date = offer.taken.date();
        let bits = (0..).zip(persons);
        let bits = bits.filter(|(_, person)| known_ones.contains(person));
        Photo {
            shot: Shot {
                id: offer.id,
                width: measured.width,
                height: measured.height,
                middle: measured.middle,
                faces: offer.faces.clone(),
                weight: WHO * who + (1.0 - WHO) * quality,
            },
            quality,
            taken: offer.taken,
            year: date.year(),
            month: usize::from(u8::from(date.month())) - 1,
            persons: bits.fold(0, |all, (bit, _)| all | 1 << bit),
            fine_view: !people && view && rank.is_some_and(|rank| rank >= FINE),
        }
    };
    known.iter().map(photo).collect()
}

/// Leaves out each photo that is much the same as a better one of its series.
fn one_of_each_series(known: &[&Known], photos: Vec<Photo>) -> Vec<Photo> {
    let worth = |i: usize| {
        let photo = &photos[i];
        photo.shot.weight + ONE_MORE * photo.persons.count_ones() as f32
    };
    let mut best_first: Vec<usize> = (0..photos.len()).collect();
    best_first.sort_by(|&a, &b| worth(b).total_cmp(&worth(a)));
    let mut stand: Vec<usize> = Vec::new();
    for photo in best_first {
        let (a, seen) = (photos[photo].taken, &known[photo].measured);
        let in_series = |&better: &usize| {
            let b = photos[better].taken;
            seen.alike(&known[better].measured) && (a.date() == b.date() || close(a, b))
        };
        if !stand.iter().any(in_series) {
            stand.push(photo);
        }
    }
    let stand: BTreeSet<usize> = stand.into_iter().collect();
    let photos = photos.into_iter().enumerate();
    let photos = photos.filter(|(place, _)| stand.contains(place));
    photos.map(|(_, photo)| photo).collect()
}

fn close(a: LocalTime, b: LocalTime) -> bool {
    a.0.abs_diff(b.0) <= SERIES_MS
}
