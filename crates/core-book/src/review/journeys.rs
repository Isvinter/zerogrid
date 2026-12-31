//! Days in a row away from home.

use std::collections::{BTreeMap, HashMap};

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::company::Company;
use super::home::metres;
use super::pieces::{Draft, Piece, has_good, main_piece, midnight};
use super::presence::Presence;
use super::{ChapterKind, DayKind, ReviewKind};
use crate::calendar::has_clock;
use crate::when::LocalTime;

/// From one day of a journey to the next: with one day between, by bike with two.
const NEXT_DAYS: i64 = 2;
const NEXT_RIDE_DAYS: i64 = 3;
/// By bike a day begins about where the last one ended.
const NEXT_RIDE_M: f64 = 8_000.0;
/// Nobody goes there and back twice for a day each.
const FAR_M: f64 = 150_000.0;
/// So many days in a row are more than day trips.
const IN_A_ROW: usize = 3;
const HOUR_MS: i64 = 60 * 60 * 1000;
/// Who is away from then on, or before that, was away overnight.
const EVENING_MS: i64 = 21 * HOUR_MS;
const MORNING_MS: i64 = 5 * HOUR_MS;
/// What a journey needs to be a chapter: days, and good photos.
const DAYS: usize = 2;
const PHOTOS: usize = 4;

/// The journeys, and the pieces that are in none, with what a review of this `kind`
/// takes of them. When somebody was on a journey does not depend on the kind.
pub(super) fn journeys<'a>(
    pieces: Vec<Piece<'a>>,
    presence: &Presence,
    home: Option<[f64; 2]>,
    kind: ReviewKind,
    company: &mut Company,
) -> (Vec<Draft<'a>>, Vec<Piece<'a>>) {
    let spans = spans(&pieces, presence, home);
    let mut found: Vec<Vec<Piece>> = vec![Vec::new(); spans.len()];
    let mut rest = Vec::new();
    for piece in pieces {
        let within = |(first, last): &(Date, Date)| (*first..=*last).contains(&piece.date);
        match spans.iter().position(within) {
            // What nobody knows the place of was on the way.
            Some(at) if !piece.at_home(home) => found[at].push(piece),
            _ => rest.push(piece),
        }
    }
    rest = company.on_days(rest);
    let mut journeys = Vec::new();
    for pieces in found {
        let (pieces, others) = company.on_journey(pieces);
        rest.extend(others);
        let taken = pieces.iter().cloned().filter_map(|mut piece| {
            if piece.what == DayKind::Home {
                piece.what = DayKind::Away;
            }
            piece.for_kind(kind)
        });
        let journey = Draft::new(ChapterKind::Journey, taken);
        if journey.days.len() >= DAYS && has_good(journey.photos(), PHOTOS) {
            journeys.push(journey);
        } else {
            rest.extend(pieces);
        }
    }
    let rest = rest.into_iter().filter_map(|piece| piece.for_kind(kind));
    (journeys, rest.collect())
}

/// The first and the last day of each journey.
fn spans(pieces: &[Piece], presence: &Presence, home: Option<[f64; 2]>) -> Vec<(Date, Date)> {
    let mut dates: BTreeMap<Date, Vec<Piece>> = BTreeMap::new();
    for piece in pieces.iter().filter(|piece| !piece.at_home(home)) {
        dates.entry(piece.date).or_default().push(piece.clone());
    }
    // A recording has a piece for each of its days.
    let mut times: HashMap<Uuid, usize> = HashMap::new();
    for id in pieces.iter().filter_map(|piece| piece.recording) {
        *times.entry(id).or_default() += 1;
    }
    let long_of = |pieces: &[Piece]| {
        let ids = pieces.iter().filter_map(|piece| piece.recording);
        ids.filter(|id| times.get(id).is_some_and(|times| *times > 1))
            .collect()
    };
    let days = dates.into_iter().map(|(date, pieces)| Away {
        long: long_of(&pieces),
        ..Away::of(date, &pieces, presence, home)
    });
    let days = days.filter(|day| day.begins || day.ends || !day.long.is_empty());
    let days: Vec<Away> = days.collect();
    let links = links(&days, presence);
    let mut spans = Vec::new();
    let mut first = None;
    for (at, day) in days.iter().enumerate() {
        let begun = *first.get_or_insert(day.date);
        if links.get(at) != Some(&Link::Sure) {
            if begun < day.date {
                spans.push((begun, day.date));
            }
            first = None;
        }
    }
    spans
}

/// Whether somebody stayed away from one day to the next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    Sure,
    /// Nothing tells.
    Open,
    No,
}

/// Between each day and the next.
fn links(days: &[Away], presence: &Presence) -> Vec<Link> {
    let pairs = days.windows(2);
    let mut links: Vec<Link> = pairs.map(|two| two[0].link(&two[1], presence)).collect();
    // One recording goes on, whatever there is on days without a point of it.
    let mut first: HashMap<Uuid, usize> = HashMap::new();
    for (at, day) in days.iter().enumerate() {
        for id in &day.long {
            links[*first.entry(*id).or_insert(at)..at].fill(Link::Sure);
        }
    }
    // Nor does it matter what there is between two rides.
    let rides: Vec<usize> = (0..days.len())
        .filter(|at| days[*at].ride.is_some())
        .collect();
    for two in rides.windows(2) {
        if days[two[0]].rides_on(&days[two[1]]) {
            links[two[0]..two[1]].fill(Link::Sure);
        }
    }
    // Many days in a row need no other proof.
    let pairs = days.windows(2).zip(&links);
    let in_a_row =
        |(two, link): (&[Away], &Link)| two[0].days_to(&two[1]) == 1 && *link != Link::No;
    let in_a_row: Vec<bool> = pairs.map(in_a_row).collect();
    let mut at = 0;
    for run in in_a_row.chunk_by(|a, b| a == b) {
        if run[0] && run.len() + 1 >= IN_A_ROW {
            links[at..at + run.len()].fill(Link::Sure);
        }
        at += run.len();
    }
    links
}

/// A day with something away from home.
struct Away {
    date: Date,
    /// Whether it began and ended there.
    begins: bool,
    ends: bool,
    /// Whether it is known to have done so far from home.
    begins_far: bool,
    ends_far: bool,
    /// The recordings of that day that are of other days as well.
    long: Vec<Uuid>,
    /// Where a day by bike did.
    ride: Option<([f64; 2], [f64; 2])>,
    /// When somebody was there at first and at last, the whole day if nobody knows.
    first: LocalTime,
    last: LocalTime,
    /// Whether that is known, and was so early or late that it tells of a night.
    from_night: bool,
    into_night: bool,
}

impl Away {
    fn of(date: Date, pieces: &[Piece], presence: &Presence, home: Option<[f64; 2]>) -> Away {
        let is_ride = |piece: &&Piece| {
            use Activity::{Bike, Longboard, Mtb};
            matches!(piece.what, DayKind::Tour(Bike | Mtb | Longboard))
        };
        let main = main_piece(pieces).filter(is_ride);
        let by_bike = main.is_some_and(|piece| piece.begin.is_some());
        let anywhere = pieces.iter().any(|piece| piece.begin.is_some());
        // Those that know their place tell where it began and ended, on a day by bike
        // only what was ridden.
        let telling = || {
            let telling = pieces.iter().filter(|piece| match anywhere {
                true => piece.begin.is_some(),
                false => piece.what.is_guessed(),
            });
            telling.filter(|piece| !by_bike || is_ride(piece))
        };
        let first = telling().min_by_key(|piece| piece.start);
        let last = telling().max_by_key(|piece| piece.end);
        let (begin, finish) = (first.and_then(|p| p.begin), last.and_then(|p| p.finish));
        let far = |place: Option<[f64; 2]>| {
            let ends = home.zip(place);
            ends.is_some_and(|(home, place)| metres(home, place) > FAR_M)
        };
        let known = presence.away_on(date);
        let guess = |time: Option<LocalTime>| time.filter(|time| has_clock(*time));
        let begun = known.map(|(first, _)| first);
        let ended = known.map(|(_, last)| last);
        let after = |ms: i64| LocalTime(midnight(date).0 + ms);
        Away {
            date,
            long: Vec::new(),
            begins: first.is_some_and(|piece| piece.begins_away(home)),
            ends: last.is_some_and(|piece| piece.ends_away(home)),
            begins_far: far(begin),
            ends_far: far(finish),
            ride: begin.zip(finish).filter(|_| by_bike),
            first: begun.or(guess(first.map(|p| p.start))).unwrap_or(after(0)),
            last: ended
                .or(guess(last.map(|p| p.end)))
                .unwrap_or(after(24 * HOUR_MS)),
            from_night: begun.is_some_and(|time| time < after(MORNING_MS)),
            into_night: ended.is_some_and(|time| time >= after(EVENING_MS)),
        }
    }

    fn days_to(&self, next: &Away) -> i64 {
        (next.date - self.date).whole_days()
    }

    fn rides_on(&self, next: &Away) -> bool {
        let near = self.ride.zip(next.ride);
        let near = near.is_some_and(|((_, end), (begin, _))| metres(end, begin) <= NEXT_RIDE_M);
        near && self.days_to(next) <= NEXT_RIDE_DAYS && self.ends && next.begins
    }

    fn link(&self, next: &Away, presence: &Presence) -> Link {
        if self.days_to(next) > NEXT_DAYS
            || !(self.ends && next.begins)
            || presence.at_home_between(self.last, next.first)
        {
            return Link::No;
        }
        let night = self.into_night || next.from_night;
        match night || (self.ends_far && next.begins_far) {
            true => Link::Sure,
            false => Link::Open,
        }
    }
}

#[cfg(test)]
mod tests;
