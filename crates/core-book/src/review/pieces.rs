//! What days are made of: recordings with their photos, and photos without one.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::home::is_away;
use super::outdoor::outdoor_days;
use super::words::usable;
use super::{
    ChapterKind, DayKind, LinePoint, PhotoFrom, ReviewFlight, ReviewInput, ReviewKind, ReviewPhoto,
    ReviewTour, Standing,
};
use crate::calendar::{same_burst, shows_people};
use crate::when::LocalTime;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// A hike with so much ascent is one in the mountains.
const MOUNTAIN_ASCENT_M: f64 = 500.0;

/// What belongs together on one day.
#[derive(Clone)]
pub(super) struct Piece<'a> {
    pub date: Date,
    pub what: DayKind,
    /// The tour or flight; the same on each day of one over several.
    pub recording: Option<Uuid>,
    pub start: LocalTime,
    pub end: LocalTime,
    /// Of a recording begin and end, over all its days, if they are known.
    pub ran: Option<(LocalTime, LocalTime)>,
    /// Where it began and ended, if anybody knows.
    pub begin: Option<[f64; 2]>,
    pub finish: Option<[f64; 2]>,
    /// In the order of time.
    pub photos: Vec<&'a ReviewPhoto>,
    pub in_mountains: bool,
}

/// A chapter as long as nobody has named it.
pub(super) struct Draft<'a> {
    pub kind: ChapterKind,
    pub days: BTreeMap<Date, Vec<Piece<'a>>>,
}

impl<'a> Draft<'a> {
    pub fn new(kind: ChapterKind, pieces: impl IntoIterator<Item = Piece<'a>>) -> Draft<'a> {
        let mut days: BTreeMap<Date, Vec<Piece>> = BTreeMap::new();
        for piece in pieces {
            days.entry(piece.date).or_default().push(piece);
        }
        Draft { kind, days }
    }

    pub fn photos(&self) -> impl Iterator<Item = &'a ReviewPhoto> {
        self.days
            .values()
            .flatten()
            .flat_map(|p| &p.photos)
            .copied()
    }
}

impl Piece<'_> {
    pub fn begins_away(&self, home: Option<[f64; 2]>) -> bool {
        self.away_at(self.begin, home)
    }

    pub fn ends_away(&self, home: Option<[f64; 2]>) -> bool {
        self.away_at(self.finish, home)
    }

    /// A day outdoors is away, if only its words say so.
    fn away_at(&self, place: Option<[f64; 2]>, home: Option<[f64; 2]>) -> bool {
        place.map_or(self.what.is_guessed(), |place| is_away(home, place))
    }

    /// Whether a photo was taken on it, not only shortly before or after.
    pub fn is_during(&self, photo: &ReviewPhoto) -> bool {
        self.ran
            .is_none_or(|(start, end)| (start..=end).contains(&photo.offer.taken))
    }

    /// With the photos a review of this kind takes; `None` if nothing is left. A book for
    /// the family tells of no recording without them.
    pub fn for_kind(mut self, kind: ReviewKind) -> Option<Self> {
        let others = matches!(self.what, DayKind::Away | DayKind::Home);
        if others && kind == ReviewKind::Outdoor {
            return None;
        }
        if others || kind == ReviewKind::Family {
            self.photos.retain(|photo| of_family(photo));
        }
        let stays = self.what.is_recorded() && kind != ReviewKind::Family;
        (stays || !self.photos.is_empty()).then_some(self)
    }

    /// Whether it is known to have begun and ended there.
    pub fn at_home(&self, home: Option<[f64; 2]>) -> bool {
        let there = |place: Option<_>| place.is_some_and(|place| !is_away(home, place));
        there(self.begin) && there(self.finish)
    }
}

/// The piece a day is named after: of equal ones one that was recorded, then the
/// longest.
pub(super) fn main_piece<'p, 'a>(pieces: &'p [Piece<'a>]) -> Option<&'p Piece<'a>> {
    let length = |piece: &Piece| piece.end.0.saturating_sub(piece.start.0);
    pieces.iter().min_by_key(|piece| {
        let guessed = piece.recording.is_none();
        (piece.what.rank(), guessed, Reverse(length(piece)))
    })
}

/// The order of photos everywhere here.
pub(super) fn in_time(photo: &ReviewPhoto) -> (LocalTime, Uuid) {
    (photo.offer.taken, photo.offer.id)
}

/// How many photos are of use, one of each burst.
pub(super) fn good<'a>(photos: impl IntoIterator<Item = &'a ReviewPhoto>) -> usize {
    bursts(photos).count()
}

/// Whether there are so many of them. It looks at no more photos than it needs.
pub(super) fn has_good<'a>(
    photos: impl IntoIterator<Item = &'a ReviewPhoto>,
    least: usize,
) -> bool {
    bursts(photos).take(least).count() >= least
}

/// The first photo of use of each burst.
fn bursts<'a>(
    photos: impl IntoIterator<Item = &'a ReviewPhoto>,
) -> impl Iterator<Item = &'a ReviewPhoto> {
    let mut photos: Vec<&ReviewPhoto> = photos.into_iter().collect();
    photos.sort_unstable_by_key(|photo| photo.offer.taken);
    let mut began = None;
    photos.into_iter().filter(move |photo| {
        let taken = photo.offer.taken;
        let is_next = !began.is_some_and(|began| same_burst(began, taken)) && usable(photo);
        if is_next {
            began = Some(taken);
        }
        is_next
    })
}

/// Whether a photo is one for the family: with somebody on it, and from a tour or
/// flight only with somebody who is known.
pub(super) fn of_family(photo: &ReviewPhoto) -> bool {
    match photo.from {
        PhotoFrom::None => shows_people(&photo.offer),
        PhotoFrom::Tour(_) | PhotoFrom::Flight(_) | PhotoFrom::LeftOut => {
            !photo.offer.persons.is_empty()
        }
    }
}

/// Everything of the period, in the order of time, whatever a review takes of it.
pub(super) fn pieces(
    input: &ReviewInput,
    period: RangeInclusive<Date>,
    home: Option<[f64; 2]>,
) -> Vec<Piece<'_>> {
    let in_period = |time: LocalTime| period.contains(&time.date());
    let mut photos: Vec<_> = input.photos.iter().collect();
    photos.retain(|photo| in_period(photo.offer.taken));
    photos.sort_by_key(|photo| in_time(photo));
    let mut recorded: HashMap<Uuid, Vec<&ReviewPhoto>> = HashMap::new();
    let mut free: BTreeMap<Date, Vec<&ReviewPhoto>> = BTreeMap::new();
    for photo in photos {
        match photo.from {
            PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => recorded.entry(id).or_default(),
            PhotoFrom::LeftOut | PhotoFrom::None => {
                free.entry(photo.offer.taken.date()).or_default()
            }
        }
        .push(photo);
    }

    let mut pieces = Vec::new();
    let tours = input
        .tours
        .iter()
        .filter(|tour| tour.standing != Standing::LeftOut);
    for tour in tours.filter(|tour| in_period(tour.start)) {
        let photos = recorded.remove(&tour.id).unwrap_or_default();
        pieces.extend(of_tour(tour, photos));
    }
    for flight in input
        .flights
        .iter()
        .filter(|flight| in_period(flight.start))
    {
        let photos = recorded.remove(&flight.values.id).unwrap_or_default();
        pieces.extend(of_flight(flight, photos));
    }
    for (date, what, ids) in outdoor_days(input.photos.iter(), home) {
        let Some(photos) = free.get_mut(&date) else {
            continue;
        };
        let ids: HashSet<Uuid> = ids.into_iter().collect();
        let (outdoors, others) = photos
            .iter()
            .partition(|photo| ids.contains(&photo.offer.id));
        *photos = others;
        pieces.extend(of_photos(date, what, outdoors));
    }
    for (date, photos) in free {
        let (away, at_home) = apart(photos, home);
        pieces.extend(of_photos(date, DayKind::Away, away));
        pieces.extend(of_photos(date, DayKind::Home, at_home));
    }
    // A recording may go on after it.
    pieces.retain(|piece: &Piece| period.contains(&piece.date));
    pieces.sort_by_key(|piece| (piece.date, piece.start, piece.recording, piece.what.rank()));
    pieces
}

/// A tour or flight with all its photos, by day; empty if there is none with this id.
pub(super) fn of_recording(input: &ReviewInput, id: Uuid) -> Vec<Piece<'_>> {
    let photos = |from: PhotoFrom| {
        let photos = input.photos.iter().filter(|photo| photo.from == from);
        let mut photos: Vec<&ReviewPhoto> = photos.collect();
        photos.sort_by_key(|photo| in_time(photo));
        photos
    };
    if let Some(tour) = input.tours.iter().find(|tour| tour.id == id) {
        return of_tour(tour, photos(PhotoFrom::Tour(id)));
    }
    let flight = input.flights.iter().find(|flight| flight.values.id == id);
    flight.map_or(Vec::new(), |flight| {
        of_flight(flight, photos(PhotoFrom::Flight(id)))
    })
}

fn of_tour<'a>(tour: &ReviewTour, photos: Vec<&'a ReviewPhoto>) -> Vec<Piece<'a>> {
    let what = DayKind::Tour(tour.activity);
    let whole = Piece {
        in_mountains: tour.activity == Activity::Hike && ascent(tour) >= MOUNTAIN_ASCENT_M,
        ..recording(tour.id, what, (tour.start, tour.end))
    };
    by_day(whole, &tour.line, photos)
}

fn of_flight<'a>(flight: &ReviewFlight, photos: Vec<&'a ReviewPhoto>) -> Vec<Piece<'a>> {
    let times = (flight.start, flight.end);
    let whole = recording(flight.values.id, DayKind::Flight, times);
    by_day(whole, &flight.line, photos)
}

fn ascent(tour: &ReviewTour) -> f64 {
    let sections = tour.values.sections.iter();
    let ascents = sections.map(|section| section.dem_ascent_m.unwrap_or(section.ascent_m));
    ascents.sum()
}

fn recording<'a>(id: Uuid, what: DayKind, (start, end): (LocalTime, LocalTime)) -> Piece<'a> {
    Piece {
        date: start.date(),
        what,
        recording: Some(id),
        start,
        end,
        ran: (start < end).then_some((start, end)),
        begin: None,
        finish: None,
        photos: Vec::new(),
        in_mountains: false,
    }
}

/// The day a time of a recording belongs to: the one it began, over midnight as well,
/// but for one of more than a day.
pub(super) fn day_of(start: LocalTime, end: LocalTime, time: LocalTime) -> Date {
    match end.0.saturating_sub(start.0) > DAY_MS {
        true => time.date().max(start.date()),
        false => start.date(),
    }
}

/// A piece for each day of a recording, also for those without a photo.
fn by_day<'a>(
    whole: Piece<'a>,
    line: &[LinePoint],
    photos: Vec<&'a ReviewPhoto>,
) -> Vec<Piece<'a>> {
    let (start, end) = (whole.start, whole.end);
    if day_of(start, end, end) == whole.date {
        let ends = (line.first().map(|p| p.at), line.last().map(|p| p.at));
        return vec![with(whole, ends, photos)];
    }
    #[derive(Default)]
    struct Day<'a> {
        points: Vec<(LocalTime, [f64; 2])>,
        photos: Vec<&'a ReviewPhoto>,
    }
    let mut days: BTreeMap<Date, Day> = BTreeMap::new();
    for point in line {
        if let Some(time) = point.time {
            let day = days.entry(day_of(start, end, time)).or_default();
            day.points.push((time, point.at));
        }
    }
    if days.is_empty() {
        // Nobody knows on which days it rested.
        let next = |date: &Date| date.next_day().filter(|date| *date <= end.date());
        let dates = std::iter::successors(Some(whole.date), next);
        days.extend(dates.map(|date| (date, Day::default())));
    }
    days.entry(whole.date).or_default();
    for photo in photos {
        let date = day_of(start, end, photo.offer.taken);
        days.entry(date).or_default().photos.push(photo);
    }
    let days = days.into_iter().map(|(date, Day { points, photos })| {
        let times = points.iter().map(|(time, _)| *time);
        let times = times.chain(photos.iter().map(|photo| photo.offer.taken));
        let ends = (points.first().map(|p| p.1), points.last().map(|p| p.1));
        let day = Piece {
            date,
            start: times.clone().min().unwrap_or(midnight(date)),
            end: times.max().unwrap_or(midnight(date)),
            ..whole.clone()
        };
        with(day, ends, photos)
    });
    days.collect()
}

pub(super) fn midnight(date: Date) -> LocalTime {
    const EPOCH: i32 = 2_440_588;
    LocalTime(i64::from(date.to_julian_day() - EPOCH) * DAY_MS)
}

type Ends = (Option<[f64; 2]>, Option<[f64; 2]>);

/// Without a line the photos tell where it was.
fn with<'a>(piece: Piece<'a>, line: Ends, photos: Vec<&'a ReviewPhoto>) -> Piece<'a> {
    let ends = ends(&photos);
    Piece {
        begin: line.0.or(ends.0),
        finish: line.1.or(ends.1),
        photos,
        ..piece
    }
}

/// Where the first and the last of the photos were taken that know it.
fn ends(photos: &[&ReviewPhoto]) -> Ends {
    let mut places = photos.iter().filter_map(|photo| photo.place);
    let first = places.next();
    (first, places.next_back().or(first))
}

pub(super) fn of_photos<'a>(
    date: Date,
    what: DayKind,
    photos: Vec<&'a ReviewPhoto>,
) -> Option<Piece<'a>> {
    let (first, last) = (photos.first()?, photos.last()?);
    let (begin, finish) = ends(&photos);
    Some(Piece {
        date,
        what,
        recording: None,
        start: first.offer.taken,
        end: last.offer.taken,
        ran: None,
        begin,
        finish,
        in_mountains: what == DayKind::Mountains,
        photos,
    })
}

/// A day of which nobody knows more than what it is called.
pub(super) fn called<'a>(date: Date, what: DayKind) -> Piece<'a> {
    let times = (midnight(date), midnight(date));
    Piece {
        recording: None,
        in_mountains: what == DayKind::Mountains,
        ..recording(Uuid::nil(), what, times)
    }
}

/// The photos of a day that were taken away from home, and the others. Those without a
/// place are away if all others are.
pub(super) fn apart(
    photos: Vec<&ReviewPhoto>,
    home: Option<[f64; 2]>,
) -> (Vec<&ReviewPhoto>, Vec<&ReviewPhoto>) {
    let away = |photo: &ReviewPhoto| photo.place.map(|place| is_away(home, place));
    let known: Vec<bool> = photos.iter().filter_map(|photo| away(photo)).collect();
    let all_away = !known.is_empty() && known.iter().all(|away| *away);
    photos
        .into_iter()
        .partition(|photo| away(photo).unwrap_or(all_away))
}
