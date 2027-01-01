//! Which days outdoors nobody recorded.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::home::{home, is_away, metres};
use super::outdoor::outdoor_days;
use super::outline::day;
use super::pieces::Piece;
use super::taken::without_photos;
use super::{LinePoint, Outline, OutlineDay, PhotoFrom, ReviewInput, ReviewPhoto, Standing};
use crate::when::LocalTime;

/// A recording so near to the photos of a day is one of that day.
const NEAR_M: f64 = 25_000.0;
/// So many degrees of latitude are more than that.
const NEAR_DEGREES: f64 = 0.23;

/// The days outdoors in the chapters and in `loose` that no recording covers, whatever
/// is ticked. A day the user calls something else counts as that. Photos that are not to be
/// in the book tell nothing of it.
pub fn unrecorded_days(outline: &Outline, input: &ReviewInput) -> BTreeSet<Date> {
    let outline = &*without_photos(outline);
    let home = home(input);
    let photos = input.photos.iter();
    let photos = photos.filter(|photo| !outline.without.contains(&photo.offer.id));
    let photos: Vec<&ReviewPhoto> = photos.collect();
    let known: HashMap<Uuid, _> = photos
        .iter()
        .map(|photo| (photo.offer.id, *photo))
        .collect();
    let found = outdoor_days(photos.iter().copied(), home).into_iter();
    let recordings = Recordings::of(input, photos, home);
    let found: BTreeMap<Date, Vec<Uuid>> = found.map(|(date, _, ids)| (date, ids)).collect();
    let chapters = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days = chapters.chain(&outline.loose).filter(|day| {
        let found = found.get(&day.date);
        // Beside what was recorded that day there may be more.
        let more = || found.is_some_and(|ids| ids.iter().any(|id| day.photos.contains(id)));
        // What was recorded is not without a recording because that is left out.
        let was_recorded = |id| known.get(id).is_some_and(|p| p.from == PhotoFrom::LeftOut);
        let is_lost = !day.photos.is_empty() && day.photos.iter().all(was_recorded);
        let guessed = day.what.is_guessed() && !is_lost;
        let is_outdoors = guessed || (day.what.is_recorded() && more());
        let photos = found.unwrap_or(&day.photos).iter();
        let photos = photos.filter_map(|id| known.get(id)?.place);
        is_outdoors && !recordings.cover(day.date, &photos.collect::<Vec<_>>())
    });
    days.map(|day| day.date).collect()
}

/// The days outdoors nobody recorded, before it is known which are in a chapter.
pub(super) fn loose(
    pieces: &[Piece],
    input: &ReviewInput,
    home: Option<[f64; 2]>,
) -> Vec<OutlineDay> {
    let recordings = Recordings::of(input, input.photos.iter().collect(), home);
    let days = pieces.iter().filter(|piece| {
        let photos = piece.photos.iter().filter_map(|photo| photo.place);
        piece.what.is_guessed() && !recordings.cover(piece.date, &photos.collect::<Vec<_>>())
    });
    let days = days.map(|piece| OutlineDay {
        ticked: false,
        ..day(piece.date, std::slice::from_ref(piece), &mut HashSet::new())
    });
    days.collect()
}

/// Those that are in the book.
struct Recordings<'a> {
    all: Vec<Recording<'a>>,
    /// Those that tell where one without a line was.
    photos: Vec<&'a ReviewPhoto>,
    home: Option<[f64; 2]>,
}

struct Recording<'a> {
    of: PhotoFrom,
    start: LocalTime,
    end: LocalTime,
    line: &'a [LinePoint],
}

impl<'a> Recordings<'a> {
    fn of(
        input: &'a ReviewInput,
        photos: Vec<&'a ReviewPhoto>,
        home: Option<[f64; 2]>,
    ) -> Recordings<'a> {
        let tours = input.tours.iter();
        let tours = tours.filter(|tour| tour.standing != Standing::LeftOut);
        let tours = tours.map(|tour| Recording {
            of: PhotoFrom::Tour(tour.id),
            start: tour.start,
            end: tour.end,
            line: &tour.line,
        });
        let flights = input.flights.iter().map(|flight| Recording {
            of: PhotoFrom::Flight(flight.values.id),
            start: flight.start,
            end: flight.end,
            line: &flight.line,
        });
        Recordings {
            all: tours.chain(flights).collect(),
            photos,
            home,
        }
    }

    /// Whether one of that day came near one of these places. If nobody knows where the
    /// photos were taken, one that began or ended away from home is enough; one that
    /// nobody knows the place of always is.
    fn cover(&self, date: Date, photos: &[[f64; 2]]) -> bool {
        let mut that_day = self.all.iter().filter(|recording| recording.is_on(date));
        that_day.any(|recording| {
            let places = recording.places(date, &self.photos);
            let (Some(first), Some(last)) = (places.first(), places.last()) else {
                return true;
            };
            match photos.is_empty() {
                true => is_away(self.home, *first) || is_away(self.home, *last),
                false => photos.iter().any(|photo| {
                    let mut near = places.iter().filter(|at| near(*photo, **at));
                    // A round from the front door is nothing of a day away.
                    let away = is_away(self.home, *photo);
                    near.any(|at| !away || is_away(self.home, *at))
                }),
            }
        })
    }
}

impl Recording<'_> {
    /// By the calendar, also if it is one day in the book.
    fn is_on(&self, date: Date) -> bool {
        (self.start.date()..=self.end.date()).contains(&date)
    }

    /// Where it was on that day; without a line as far as its photos tell.
    fn places(&self, date: Date, photos: &[&ReviewPhoto]) -> Vec<[f64; 2]> {
        if !self.line.is_empty() {
            let points = self.line.iter();
            let points = points.filter(|point| point.time.is_none_or(|time| time.date() == date));
            return points.map(|point| point.at).collect();
        }
        let photos = photos.iter();
        let photos =
            photos.filter(|photo| photo.from == self.of && photo.offer.taken.date() == date);
        photos.filter_map(|photo| photo.place).collect()
    }
}

/// Lines are long, so what is far to the north or south is not reckoned.
fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < NEAR_DEGREES && metres(a, b) <= NEAR_M
}

#[cfg(test)]
mod tests;
