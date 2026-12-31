//! Made-up years for the tests.

use std::path::PathBuf;

use core_stats::{FlightInput, TourInput};
use core_track::Activity;
use time::{Date, Month};
use uuid::Uuid;

use super::{
    Chapter, Extent, LinePoint, Outline, PhotoFrom, ReviewFlight, ReviewInput, ReviewKind,
    ReviewOrder, ReviewPhoto, ReviewTour, Standing, outline,
};
use crate::calendar::Offer;
use crate::describe::Shows;
use crate::when::LocalTime;

/// The middle of one of the fields [`home`](super::home::home) counts in.
pub const HOME: [f64; 2] = [48.01, 11.01];
const YEAR: i32 = 2030;
const MINUTE: i64 = 60_000;

pub fn date(month: u8, day: u8) -> Date {
    Date::from_calendar_date(YEAR, Month::try_from(month).unwrap(), day).unwrap()
}

/// A minute of a day; 0 is midnight, so only the day is known.
pub fn at(day: Date, minute: i64) -> LocalTime {
    let days = i64::from(day.to_julian_day() - 2_440_588);
    LocalTime((days * 24 * 60 + minute) * MINUTE)
}

/// So many kilometres north of home.
pub fn km(north: f64) -> [f64; 2] {
    [HOME[0] + north / 111.195, HOME[1]]
}

/// A view without words.
pub fn photo(id: u128, taken: LocalTime, place: Option<[f64; 2]>) -> ReviewPhoto {
    ReviewPhoto {
        offer: Offer {
            id: Uuid::from_u128(id),
            file: PathBuf::from("/geheim/bild.jpg"),
            taken,
            persons: Vec::new(),
            faces: Vec::new(),
            people: 0,
            shows: Some(Shows::Landscape),
        },
        place,
        words: Vec::new(),
        sentence: String::new(),
        from: PhotoFrom::None,
        always_outdoor: false,
    }
}

/// So many views of a day with a word, ten minutes apart from 10:00 on. Their ids
/// follow `id`.
pub fn views(id: u128, day: Date, count: u128, word: &str, place: [f64; 2]) -> Vec<ReviewPhoto> {
    let photo = |i: u128| ReviewPhoto {
        words: vec![word.to_owned()],
        ..photo(id + i, at(day, 600 + 10 * i as i64), Some(place))
    };
    (0..count).map(photo).collect()
}

/// The same with somebody on them no one knows.
pub fn people(id: u128, day: Date, count: u128, place: [f64; 2]) -> Vec<ReviewPhoto> {
    let mut photos = views(id, day, count, "Mann", place);
    for photo in &mut photos {
        photo.offer.shows = Some(Shows::People);
        photo.offer.people = 1;
    }
    photos
}

pub fn from(photos: Vec<ReviewPhoto>, from: PhotoFrom) -> Vec<ReviewPhoto> {
    let of = |photo| ReviewPhoto { from, ..photo };
    photos.into_iter().map(of).collect()
}

/// From 9:00 to 16:00, from one place to another.
pub fn tour(id: u128, activity: Activity, day: Date, places: [[f64; 2]; 2]) -> ReviewTour {
    let (start, end) = (at(day, 540), at(day, 960));
    let point = |at, time| LinePoint {
        at,
        ele: None,
        time: Some(time),
    };
    ReviewTour {
        id: Uuid::from_u128(id),
        activity,
        start,
        end,
        line: vec![point(places[0], start), point(places[1], end)],
        values: TourInput {
            id: Uuid::from_u128(id),
            name: Some("Geheimtal".into()),
            sections: Vec::new(),
            energy_kcal: Vec::new(),
        },
        notes: Vec::new(),
        standing: Standing::Counts,
    }
}

pub fn flight(id: u128, day: Date, place: [f64; 2]) -> ReviewFlight {
    let tour = tour(id, Activity::Other, day, [place, place]);
    ReviewFlight {
        start: tour.start,
        end: tour.end,
        line: tour.line,
        values: FlightInput {
            id: tour.id,
            label: "Geheimberg".into(),
            at_ms: None,
            day: None,
            duration_s: None,
            max_altitude_m: None,
            path_m: None,
            max_climb_mps: None,
            min_climb_mps: None,
            site: None,
        },
    }
}

/// A month at home, which is no chapter: a view of each day.
pub fn at_home() -> ReviewInput {
    let views = (1..=28).map(|day| photo(900_000 + day, at(date(11, day as u8), 700), Some(HOME)));
    ReviewInput {
        photos: views.collect(),
        ..ReviewInput::default()
    }
}

/// Adds a tour with so many photos, whose ids follow 100 times its own.
pub fn add_tour(input: &mut ReviewInput, tour: ReviewTour, photos: u128) {
    let (id, day) = (tour.id, tour.start.date());
    let place = tour.line.last().map_or(HOME, |point| point.at);
    let views = views(id.as_u128() * 100, day, photos, "Himmel", place);
    input.photos.extend(from(views, PhotoFrom::Tour(id)));
    input.tours.push(tour);
}

pub fn order(kind: ReviewKind) -> ReviewOrder {
    ReviewOrder {
        from: date(1, 1),
        to: date(12, 31),
        kind,
        extent: Extent::Normal,
        persons: Vec::new(),
        title: "Geheimjahr".into(),
        below: "Geheimzeile".into(),
    }
}

pub fn outlined(input: &ReviewInput, kind: ReviewKind) -> Outline {
    outline(input, &order(kind))
}

pub fn titles_of(outline: &Outline) -> Vec<&str> {
    let chapters = outline.chapters.iter();
    chapters.map(|chapter| chapter.title.as_str()).collect()
}

pub fn dates(chapter: &Chapter) -> Vec<Date> {
    chapter.days.iter().map(|day| day.date).collect()
}

/// As numbers, sorted.
pub fn numbers<'a>(ids: impl IntoIterator<Item = &'a Uuid>) -> Vec<u128> {
    let mut numbers: Vec<u128> = ids.into_iter().map(Uuid::as_u128).collect();
    numbers.sort_unstable();
    numbers
}
