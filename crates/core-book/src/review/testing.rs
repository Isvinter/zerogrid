//! Made-up years for the tests.

use std::collections::HashSet;
use std::path::PathBuf;

use core_stats::{FlightInput, TourInput};
use core_track::Activity;
use time::{Date, Month};
use uuid::Uuid;

use super::{
    Chapter, ChapterKind, DayKind, Extent, LinePoint, Named, Outline, OutlineDay, PhotoFrom,
    PlannedPages, ReviewFlight, ReviewInput, ReviewKind, ReviewOrder, ReviewPhoto, ReviewTour,
    Standing, outline, shortlist_review, spread,
};
use crate::calendar::{Known, Offer};
use crate::describe::Shows;
use crate::model::Kind;
use crate::picture::Measured;
use crate::select::Judgement;
use crate::when::LocalTime;

/// The middle of one of the fields [`home`](super::home::home) counts in.
pub const HOME: [f64; 2] = [48.01, 11.01];
pub const EMMA: Uuid = Uuid::from_u128(1 << 100);
pub const OMA: Uuid = Uuid::from_u128(2 << 100);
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

/// A year with something of everything.
pub fn full() -> ReviewInput {
    let mut input = at_home();
    let mut id = 1;
    let mut add = |activity, month, day, places, photos| {
        add_tour(
            &mut input,
            tour(id, activity, date(month, day), places),
            photos,
        );
        id += 1;
    };
    // To the sea and back, rounds after work, two days in the mountains.
    add(Activity::Bike, 8, 3, [HOME, km(80.0)], 3);
    add(Activity::Bike, 8, 4, [km(80.0), km(170.0)], 5);
    add(Activity::Bike, 8, 6, [km(170.0), HOME], 0);
    for day in 1..=20 {
        add(Activity::Bike, 5, day, [HOME, HOME], 0);
    }
    for day in [2, 9, 16, 23] {
        add(Activity::Hike, 9, day, [km(60.0); 2], 4);
    }
    // A single day, and one that was recorded.
    let photos = views(55_000, date(11, 10), 4, "Berg", km(70.0));
    input.photos.extend(photos);
    let photos = views(56_000, date(9, 9), 3, "Berg", km(60.0));
    input.photos.extend(photos);
    let hike = input.photos.last_mut().unwrap();
    hike.offer.persons = vec![EMMA, OMA];
    for (i, day) in (0..).zip([5, 6, 12, 20]) {
        let photos = views(50_000 + 100 * i, date(2, day), 6, "Skitour", km(170.0));
        input.photos.extend(photos);
    }
    for day in 1..=9 {
        let id = 60_000 + 100 * u128::from(day);
        input.photos.extend(people(id, date(12, day), 2, HOME));
    }
    for day in 10..=12 {
        let id = 60_000 + 100 * u128::from(day);
        input.photos.extend(people(id, date(4, day), 5, km(400.0)));
    }
    let flight = flight(500, date(7, 1), km(50.0));
    input.flights.push(flight);
    input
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

/// A review by hand: chapters of days with so many photos each, all known.
pub struct Sample {
    pub input: ReviewInput,
    pub outline: Outline,
    pub order: ReviewOrder,
    pub known: Vec<Known>,
}

impl Sample {
    pub fn new(kind: ReviewKind, extent: Extent) -> Sample {
        let tour = tour(1, Activity::Hike, date(1, 1), [HOME; 2]);
        Sample {
            input: ReviewInput {
                tours: vec![tour],
                ..ReviewInput::default()
            },
            outline: outlined(&ReviewInput::default(), kind),
            order: ReviewOrder {
                extent,
                ..order(kind)
            },
            known: Vec::new(),
        }
    }

    /// Adds a chapter and says which it is. The photos of a day are 20 minutes apart
    /// from 8:00 on and at one place, each day at another; no two are alike, the marks
    /// go from 4 to 9.
    pub fn chapter(&mut self, kind: ChapterKind, days: &[(Date, DayKind, usize)]) -> usize {
        let days = days.iter().map(|&(date, what, photos)| {
            let photos = (0..photos).map(|i| {
                let number = self.known.len();
                let place = km(50.0 + 5.0 * f64::from(date.ordinal()));
                let taken = at(date, 480 + 20 * i as i64);
                let photo = photo(number as u128 + 1, taken, Some(place));
                self.known.push(known(&photo));
                self.input.photos.push(photo);
                self.known[number].offer.id
            });
            OutlineDay {
                date,
                what,
                tours: Vec::new(),
                flights: Vec::new(),
                photos: photos.collect(),
                ticked: true,
            }
        });
        let days = days.collect();
        self.outline.chapters.push(Chapter {
            id: Uuid::from_u128(self.outline.chapters.len() as u128),
            kind,
            title: "Geheimtitel".into(),
            keywords: String::new(),
            ticked: true,
            own_title: false,
            days,
        });
        self.outline.chapters.len() - 1
    }

    /// Changes a photo, by its number from 0 on, where it is offered and where it is
    /// known.
    pub fn change(&mut self, number: usize, change: impl Fn(&mut Known)) {
        change(&mut self.known[number]);
        self.input.photos[number].offer = self.known[number].offer.clone();
    }

    pub fn lists(&self) -> Vec<Vec<Uuid>> {
        shortlist_review(&self.input, &self.outline, &self.order)
    }

    /// As the caller does it: only what is listed is known.
    pub fn planned(&self, named: &Named) -> PlannedPages {
        let lists = self.lists();
        let listed: HashSet<&Uuid> = lists.iter().flatten().collect();
        let known = self.known.iter();
        let known: Vec<Known> = known
            .filter(|known| listed.contains(&known.offer.id))
            .cloned()
            .collect();
        spread(
            &known,
            &lists,
            &self.input,
            &self.outline,
            named,
            &self.order,
        )
    }
}

/// So many days in a row, each with so many photos.
pub fn row(first: Date, days: i64, what: DayKind, photos: usize) -> Vec<(Date, DayKind, usize)> {
    let day = |i| (first + time::Duration::days(i), what, photos);
    (0..days).map(day).collect()
}

/// Of 4:3, like no other.
pub fn known(photo: &ReviewPhoto) -> Known {
    let chance = mixed(photo.offer.id.as_u128() as u64);
    Known {
        offer: photo.offer.clone(),
        measured: Measured {
            width: 3600,
            height: 2700,
            sharpness: 100.0 + (chance % 100) as f32,
            exposure: 1.0,
            print: chance,
            middle: 0.5,
        },
        mark: Some(Judgement::new(
            4.0 + (chance >> 8) as f32 % 50.0 / 10.0,
            Kind::Landscape,
        )),
        refused: false,
    }
}

/// Numbers that look like chance, but are the same each time.
pub fn mixed(number: u64) -> u64 {
    let mut x = number.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
