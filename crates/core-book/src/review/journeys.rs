//! Days in a row away from home.

use std::collections::BTreeMap;

use core_track::Activity;
use time::Date;

use super::home::metres;
use super::pieces::{Draft, Piece, main_piece};
use super::words::usable;
use super::{ChapterKind, DayKind};

/// From one day of a journey to the next: with one day between, by bike with two.
const NEXT_DAYS: i64 = 2;
const NEXT_RIDE_DAYS: i64 = 3;
/// By bike a day begins about where the last one ended.
const NEXT_RIDE_M: f64 = 8_000.0;

/// The journeys, and the pieces that are in none. A journey without a photo that is of
/// use is no chapter.
pub(super) fn journeys<'a>(
    pieces: Vec<Piece<'a>>,
    home: Option<[f64; 2]>,
) -> (Vec<Draft<'a>>, Vec<Piece<'a>>) {
    let spans = spans(&pieces, home);
    let mut found: Vec<Vec<Piece>> = vec![Vec::new(); spans.len()];
    let mut rest = Vec::new();
    for mut piece in pieces {
        let span = spans
            .iter()
            .position(|(first, last)| (first..=last).contains(&&piece.date));
        match span {
            // What nobody knows the place of was on the way.
            Some(at) if !piece.at_home(home) => {
                piece.what = match piece.what {
                    DayKind::Home => DayKind::Away,
                    what => what,
                };
                found[at].push(piece);
            }
            _ => rest.push(piece),
        }
    }
    let mut journeys = Vec::new();
    for pieces in found {
        let mut photos = pieces.iter().flat_map(|piece| &piece.photos);
        if photos.any(|photo| usable(photo)) {
            journeys.push(Draft::new(ChapterKind::Journey, pieces));
        } else {
            rest.extend(pieces);
        }
    }
    (journeys, rest)
}

/// The first and the last day of each journey.
fn spans(pieces: &[Piece], home: Option<[f64; 2]>) -> Vec<(Date, Date)> {
    let mut dates: BTreeMap<Date, Vec<Piece>> = BTreeMap::new();
    for piece in pieces.iter().filter(|piece| !piece.at_home(home)) {
        dates.entry(piece.date).or_default().push(piece.clone());
    }
    let days = dates
        .into_iter()
        .map(|(date, pieces)| Away::of(date, &pieces, home));
    let days: Vec<Away> = days.filter(|day| day.begins || day.ends).collect();
    let journeys = days.chunk_by(Away::goes_on);
    let ends = journeys.filter_map(|days| Some((days.first()?.date, days.last()?.date)));
    ends.filter(|(first, last)| first < last).collect()
}

/// A day with something away from home.
struct Away {
    date: Date,
    /// Whether it began and ended there.
    begins: bool,
    ends: bool,
    /// Where it did, if it was a day by bike.
    ride: Option<([f64; 2], [f64; 2])>,
}

impl Away {
    fn of(date: Date, pieces: &[Piece], home: Option<[f64; 2]>) -> Away {
        let is_ride = |piece: &&Piece| {
            use Activity::{Bike, Longboard, Mtb};
            matches!(piece.what, DayKind::Tour(Bike | Mtb | Longboard))
        };
        let main = main_piece(pieces).filter(is_ride);
        let by_bike = main.is_some_and(|piece| piece.begin.is_some());
        // On a day by bike only what was ridden tells where it began and ended.
        let known = || {
            let known = |piece: &&Piece| piece.begin.is_some() || piece.begins_away(home);
            let pieces = pieces.iter().filter(known);
            pieces.filter(|piece| !by_bike || is_ride(piece))
        };
        let first = known().min_by_key(|piece| piece.start);
        let last = known().max_by_key(|piece| piece.end);
        let ride = first.and_then(|p| p.begin).zip(last.and_then(|p| p.finish));
        Away {
            date,
            begins: first.is_some_and(|piece| piece.begins_away(home)),
            ends: last.is_some_and(|piece| piece.ends_away(home)),
            ride: ride.filter(|_| by_bike),
        }
    }

    fn goes_on(&self, next: &Away) -> bool {
        let days = (next.date - self.date).whole_days();
        let near = match (self.ride, next.ride) {
            (Some((_, end)), Some((begin, _))) => {
                days <= NEXT_RIDE_DAYS && metres(end, begin) <= NEXT_RIDE_M
            }
            _ => days <= NEXT_DAYS,
        };
        near && self.ends && next.begins
    }
}

#[cfg(test)]
mod tests;
