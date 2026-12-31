//! What there is to choose from, and how much each photo is worth.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use uuid::Uuid;

use super::{Known, kept_out};
use crate::calendar::shortlist::{has_clock, months, shows_people};
use crate::calendar::{Cut, Shot, Wanted, fields, frame};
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
/// From this place among the marks on a view is especially good; without marks,
/// if it is measured this good both among all photos and among the views, which
/// tend to be sharper.
const FINE: f32 = 0.85;
/// What a view that was only measured gets of what an especially good one gets.
/// So it still has to be clearly better than the people of its month.
const MEASURED: f32 = 0.5;

/// How much a person more counts when the best of a series is chosen: someone
/// may be recognised on one of the photos only.
const ONE_MORE: f32 = 0.1;
/// A person on photos of no more months than this is rare: of a series the photo
/// with this person stands, however good the others are.
const RARE: usize = 6;
/// Photos much the same are a series if taken this close in time, or on one day
/// if the time of one is not known: a messenger drops it.
const SERIES_MS: u64 = 10 * 60 * 1000;
/// The least resolution for a photo to look good in print, and the cuts that
/// show whether it can: the fields over the whole height.
const DPI: f32 = 150.0;
const USUAL: [Cut; 3] = [Cut::One, Cut::Halves, Cut::ThreeTall];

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
    /// 1 for an especially good view without people, less if it was only
    /// measured, 0 for all others.
    pub fine_view: f32,
}

impl Photo {
    /// Whether the two were taken within a few minutes.
    pub fn same_moment(&self, other: &Photo) -> bool {
        has_clock(self.taken) && has_clock(other.taken) && close(self.taken.0, other.taken.0)
    }
}

impl Supply {
    pub fn new(known: &[Known], lists: &[Vec<Uuid>; 12], wanted: &Wanted) -> Supply {
        let out = kept_out(known, |_, _| false);
        let mut known: Vec<&Known> = known
            .iter()
            .filter(|known| known.measured.width > 0 && known.measured.height > 0)
            .filter(|known| !out.contains(&known.offer.id))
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

    /// Whether there are photos of the month of `sheet`.
    pub fn has_own(&self, sheet: usize) -> bool {
        let own = |&photo: &usize| self.photos[photo].month == self.months[sheet];
        self.lists[sheet].iter().any(own)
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

/// What a photo is weighed against: all others.
pub(crate) struct Scale {
    /// Empty if too few photos have a mark.
    ranks: HashMap<Uuid, f32>,
    /// In the order of the photos.
    sharpnesses: Vec<f32>,
}

impl Scale {
    pub fn new(known: &[&Known]) -> Scale {
        let marks: HashMap<Uuid, Judgement> = known
            .iter()
            .filter_map(|known| Some((known.offer.id, known.mark?)))
            .collect();
        let mut ranks = ranks(&marks);
        if (ranks.len() as f32) < JUDGED * known.len() as f32 {
            ranks.clear();
        }
        Scale {
            ranks,
            sharpnesses: known.iter().map(|k| sharpness(&k.measured)).collect(),
        }
    }

    /// How good a photo is, from 0 to 1, whoever is on it.
    pub fn quality(&self, known: &Known) -> f32 {
        let seen = self.seen(known);
        match self.ranks.is_empty() {
            true => seen,
            false => {
                let rank = self.ranks.get(&known.offer.id);
                MARK * rank.unwrap_or(&UNJUDGED) + (1.0 - MARK) * seen
            }
        }
    }

    /// The same as far as it was measured.
    fn seen(&self, known: &Known) -> f32 {
        score(&known.measured, &self.sharpnesses)
    }
}

/// Weighs the photos, each against all others.
fn rate(known: &[&Known], persons: &[Uuid], wanted: &Wanted) -> Vec<Photo> {
    let scale = Scale::new(known);
    let views = known.iter().zip(&scale.sharpnesses);
    let views = views.filter(|(known, _)| !has_people(known) && is_view(known));
    let views: Vec<f32> = views.map(|(_, &sharpness)| sharpness).collect();

    let photo = |known: &&Known| {
        let (offer, measured) = (&known.offer, &known.measured);
        let (people, view) = (has_people(known), is_view(known));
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
        let quality = scale.quality(known);
        let measured_fine = || scale.seen(known).min(score(measured, &views)) >= FINE;
        let fine_view = match scale.ranks.get(&offer.id) {
            _ if people || !view => 0.0,
            Some(&rank) if rank >= FINE => 1.0,
            None if scale.ranks.is_empty() && measured_fine() => MEASURED,
            _ => 0.0,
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
            fine_view,
        }
    };
    known.iter().map(photo).collect()
}

pub(crate) fn has_people(known: &Known) -> bool {
    shows_people(&known.offer) || known.mark.is_some_and(|mark| mark.kind == Kind::People)
}

/// Whether it shows a view, or nobody looked at it yet.
pub(crate) fn is_view(known: &Known) -> bool {
    match known.offer.shows {
        Some(shows) => matches!(shows, Shows::Landscape | Shows::Building),
        None => known.mark.is_none_or(|mark| mark.kind == Kind::Landscape),
    }
}

/// Leaves out each photo that is much the same as a better one of its series.
/// Better is what can be printed well, then what shows rare persons, then what
/// weighs more.
fn one_of_each_series(known: &[&Known], photos: Vec<Photo>) -> Vec<Photo> {
    let in_series = |a: usize, b: usize| {
        let (seen, other) = (&known[a].measured, &known[b].measured);
        seen.alike(other) && same_time(photos[a].taken, photos[b].taken)
    };
    let rare = rare_persons(&photos);
    let worth: Vec<(u8, u32, f32)> = photos
        .iter()
        .map(|photo| {
            let more = ONE_MORE * photo.persons.count_ones() as f32;
            let rare = (photo.persons & rare).count_ones();
            (printable(&photo.shot), rare, photo.shot.weight + more)
        })
        .collect();
    let mut best_first: Vec<usize> = (0..photos.len()).collect();
    best_first.sort_by(|&a, &b| {
        let (a, b) = (worth[a], worth[b]);
        (b.0, b.1).cmp(&(a.0, a.1)).then(b.2.total_cmp(&a.2))
    });
    let mut stand = BTreeSet::new();
    for photo in best_first {
        if !stand.iter().any(|&better| in_series(photo, better)) {
            stand.insert(photo);
        }
    }
    let photos = photos.into_iter().enumerate();
    let photos = photos.filter(|(place, _)| stand.contains(place));
    photos.map(|(_, photo)| photo).collect()
}

/// The persons on photos of a few months only, a bit each.
fn rare_persons(photos: &[Photo]) -> u64 {
    let mut months = [0_u64; 12];
    for photo in photos {
        months[photo.month] |= photo.persons;
    }
    let seen = |person: &usize| months.iter().filter(|&&on| on >> person & 1 == 1).count();
    let rare = (0..PERSONS).filter(|person| (1..=RARE).contains(&seen(person)));
    rare.fold(0, |all, person| all | 1 << person)
}

/// How well it can be printed in one of the usual fields: 3 with all faces whole
/// and fine enough, 2 or 1 with only the first or the second.
pub(crate) fn printable(shot: &Shot) -> u8 {
    let in_field = |&cut: &Cut| {
        let framed = frame(shot, fields(cut)[0]);
        2 * u8::from(framed.harmed == 0) + u8::from(framed.dpi >= DPI)
    };
    USUAL.iter().map(in_field).max().unwrap_or(0)
}

/// Whether two photos may be of one series by when they were taken.
pub(crate) fn same_time(a: LocalTime, b: LocalTime) -> bool {
    match has_clock(a) && has_clock(b) {
        true => close(a.0, b.0),
        false => a.date() == b.date(),
    }
}

/// Whether two times are of the same moment.
pub(crate) fn close(a: i64, b: i64) -> bool {
    a.abs_diff(b) <= SERIES_MS
}
