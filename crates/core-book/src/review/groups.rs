//! Days of one kind, which are no journey.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use time::Date;
use uuid::Uuid;

use super::naming::Sort;
use super::pieces::{Draft, Piece, good, has_good};
use super::words::usable;
use super::{ChapterKind, ReviewPhoto};

/// Five weeks.
const APART_DAYS: i64 = 35;
/// Either is enough for a chapter.
const DAYS: usize = 3;
const PHOTOS: usize = 10;
/// Or so many, if somebody wrote or said something on one of its days, or flew from a tour.
const PHOTOS_OF_SPECIAL: usize = 4;

/// At most as many groups as there is `room` for, if some of a kind can be joined, and
/// the pieces that are in none. `noted` are the recordings with a note.
pub(super) fn groups<'a>(
    pieces: Vec<Piece<'a>>,
    room: usize,
    noted: &HashSet<Uuid>,
) -> (Vec<Draft<'a>>, Vec<Piece<'a>>) {
    let flown = Flown::of(&pieces);
    let mut rest = Vec::new();
    let mut days: BTreeMap<(Sort, Date), Vec<Piece>> = BTreeMap::new();
    for piece in pieces {
        match Sort::of(piece.what) {
            Some(sort) => days.entry((sort, piece.date)).or_default().push(piece),
            None => rest.push(piece),
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    for ((sort, date), pieces) in days {
        let mut photos = pieces.iter().flat_map(|piece| &piece.photos);
        if !photos.any(|photo| usable(photo)) {
            rest.extend(pieces);
            continue;
        }
        let goes_on = |group: &&mut Group| {
            group.sort == sort && (date - group.last).whole_days() <= APART_DAYS
        };
        match groups.last_mut().filter(goes_on) {
            Some(group) => {
                group.last = date;
                group.pieces.extend(pieces);
            }
            None => groups.push(Group {
                sort,
                last: date,
                pieces,
            }),
        }
    }
    let (strong, weak): (Vec<Group>, Vec<Group>) = groups.into_iter().partition(|group| {
        group.dates().len() >= DAYS || has_good(photos_of(&group.pieces), PHOTOS)
    });
    let mut weak: Vec<(Sort, BTreeSet<Date>)> = weak
        .into_iter()
        .map(|group| {
            let key = (group.sort, group.dates());
            rest.extend(group.pieces);
            key
        })
        .collect();
    let mut chapters = strong;
    for group in &mut chapters {
        group.pieces.extend(same_days(&group.pieces, &mut rest));
    }
    // A flight stands with the hike up to it, if there is one.
    weak.sort_by_key(|(sort, _)| *sort == Sort::Flight);
    for (sort, dates) in weak {
        let is_of_it =
            |piece: &mut Piece| Sort::of(piece.what) == Some(sort) && dates.contains(&piece.date);
        let mut pieces: Vec<Piece> = rest.extract_if(.., is_of_it).collect();
        let is_special = pieces.iter().any(|piece| {
            let is_noted = piece.recording.is_some_and(|id| noted.contains(&id));
            is_noted || flown.has_both(piece)
        });
        pieces.extend(same_days(&pieces, &mut rest));
        match (
            is_special && has_good(photos_of(&pieces), PHOTOS_OF_SPECIAL),
            dates.last(),
        ) {
            (true, Some(last)) => chapters.push(Group {
                sort,
                last: *last,
                pieces,
            }),
            _ => rest.extend(pieces),
        }
    }
    chapters.sort_by_key(|group| (group.sort, group.last));
    let chapters = chapters.into_iter().map(|group| {
        let photos = good(photos_of(&group.pieces));
        (group, photos)
    });
    let mut chapters: Vec<(Group, usize)> = chapters.collect();
    join(&mut chapters, room);
    let drafts = chapters.into_iter();
    let drafts = drafts.map(|(group, _)| Draft::new(ChapterKind::Group, group.pieces));
    (drafts.collect(), rest)
}

fn photos_of<'a>(pieces: &[Piece<'a>]) -> impl Iterator<Item = &'a ReviewPhoto> {
    pieces.iter().flat_map(|piece| &piece.photos).copied()
}

/// Whether a recording is a flight; `None` for a day only photos tell of.
fn is_flight(piece: &Piece) -> Option<bool> {
    let is_flight = Sort::of(piece.what) == Some(Sort::Flight);
    piece.what.is_recorded().then_some(is_flight)
}

/// The days with a flight, and those with another recording.
#[derive(Default)]
struct Flown {
    flights: BTreeSet<Date>,
    tours: BTreeSet<Date>,
}

impl Flown {
    fn of(pieces: &[Piece]) -> Flown {
        let mut flown = Flown::default();
        for piece in pieces {
            match is_flight(piece) {
                Some(true) => flown.flights.insert(piece.date),
                Some(false) => flown.tours.insert(piece.date),
                None => false,
            };
        }
        flown
    }

    /// Whether it is a flight on a day with a tour, or the other way round.
    fn has_both(&self, piece: &Piece) -> bool {
        is_flight(piece).is_some_and(|is_flight| {
            let others = if is_flight {
                &self.tours
            } else {
                &self.flights
            };
            others.contains(&piece.date)
        })
    }
}

/// Takes the flights on days with a tour in `pieces` out of `rest`, and the tours on days
/// with a flight: they are told as one day.
fn same_days<'a>(pieces: &[Piece<'a>], rest: &mut Vec<Piece<'a>>) -> Vec<Piece<'a>> {
    let flown = Flown::of(pieces);
    rest.extract_if(.., |piece| flown.has_both(piece)).collect()
}

struct Group<'a> {
    sort: Sort,
    last: Date,
    pieces: Vec<Piece<'a>>,
}

impl Group<'_> {
    fn dates(&self) -> BTreeSet<Date> {
        self.pieces.iter().map(|piece| piece.date).collect()
    }
}

/// Joins the two neighbours of a kind with the fewest good photos, the first of equal
/// ones, until there is room for all. Groups of a kind are side by side, in the order
/// of time.
fn join(groups: &mut Vec<(Group, usize)>, room: usize) {
    while groups.len() > room {
        let pairs = groups.windows(2).enumerate();
        let pairs = pairs.filter(|(_, two)| two[0].0.sort == two[1].0.sort);
        let Some((at, _)) = pairs.min_by_key(|(_, two)| two[0].1 + two[1].1) else {
            return;
        };
        let (next, photos) = groups.remove(at + 1);
        let (group, before) = &mut groups[at];
        group.last = next.last;
        group.pieces.extend(next.pieces);
        *before += photos;
    }
}

#[cfg(test)]
mod tests;
