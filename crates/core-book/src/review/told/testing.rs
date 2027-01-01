//! A finished review by hand, with the year it was made of.

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::{ReviewTold, tell, told_of};
use crate::calendar::{CalendarPhoto, Cut};
use crate::review::book::tests::{closing_page, numbers_page, photo as sized, sample};
use crate::review::named::told as told_place;
use crate::review::telling::testing::{Made, peak, town};
use crate::review::testing::{at, date, flight, km, outlined, photo, tour};
use crate::review::{
    Chapter, ChapterKind, DayKind, MadeAs, Named, Outline, OutlineDay, PhotoPage, Review,
    ReviewChapter, ReviewInput, ReviewKind, ReviewTour,
};
use crate::when::LocalTime;

/// Each day has so many photos the review knows, and two more.
pub const KNOWN: u8 = 6;
const ALL: u8 = KNOWN + 2;
const TONES: [[u8; 3]; 4] = [[200, 40, 40], [40, 160, 40], [40, 60, 200], [180, 170, 20]];

/// The n-th photo of a day, from 1 on.
pub fn of_day(month: u8, day: u8, n: u8) -> Uuid {
    Uuid::from_u128(u128::from(month) * 10_000 + u128::from(day) * 100 + u128::from(n))
}

/// What it was made of stays, to tell of it again.
pub struct Finished {
    pub review: Review,
    pub told: ReviewTold,
    pub input: ReviewInput,
    pub outline: Outline,
    pub named: Named,
}

/// Three chapters of the four of its outline:
/// - on ski, with a tour of three days from 10 to 12 February, one on the 20th and a flight
///   on the 21st,
/// - by bike from 3 to 6 August, each day ten times as many kilometres as its number says;
///   what was on the 7th has no tick,
/// - September, a month without a page to open it.
pub fn finished(kind: ReviewKind) -> Finished {
    let mut year = Finished {
        review: sample(kind),
        told: ReviewTold {
            version: 0,
            chapters: Vec::new(),
        },
        input: ReviewInput::default(),
        outline: outlined(&ReviewInput::default(), kind),
        named: Named::default(),
    };
    year.review.photos.clear();
    year.review.chapters.clear();
    year.review.numbers = numbers_page();
    year.review.closing = closing_page();

    let mut long = Made::with_values(ski(1, 10), 30_000.0, 900.0);
    long.end = at(date(2, 12), 700);
    year.input.tours = vec![long, Made::with_values(ski(2, 20), 8_000.0, 1_050.0)];
    let mut flown = flight(500, date(2, 21), km(100.0));
    flown.values.duration_s = Some(1_800);
    year.input.flights = vec![flown];
    for day in 3..=7 {
        let way = [km(100.0), km(110.0)];
        let ride = tour(u128::from(day), Activity::Bike, date(8, day), way);
        let far = 10_000.0 * f64::from(day);
        year.input.tours.push(Made::with_values(ride, far, 0.0));
    }

    let skied = DayKind::Tour(Activity::SkiTour);
    let ridden = DayKind::Tour(Activity::Bike);
    let none: &[u128] = &[];
    year.chapter(
        ChapterKind::Group,
        &[
            (date(2, 10), skied, &[1]),
            (date(2, 12), skied, none),
            (date(2, 20), skied, &[2]),
            (date(2, 21), DayKind::Flight, &[500]),
        ],
    );
    year.chapter(
        ChapterKind::Group,
        &[(date(5, 1), DayKind::Mountains, none)],
    );
    let ride = |day: u8| (date(8, day), ridden, [u128::from(day)]);
    let rides = [3, 4, 5, 6, 7].map(ride);
    let rides = rides
        .each_ref()
        .map(|(date, what, ids)| (*date, *what, &ids[..]));
    year.chapter(ChapterKind::Journey, &rides);
    let month = ChapterKind::Month {
        year: 2030,
        month: 9,
    };
    let at_home = [2, 9, 16].map(|day| (date(9, day), DayKind::Home, none));
    year.chapter(month, &at_home);
    year.outline.chapters[1].ticked = false;
    year.outline.chapters[2].days[4].ticked = false;

    year.print(
        1,
        Some((10, 1)),
        &[&[(10, 2), (12, 1)], &[(20, 1), (20, 2), (21, 1)]],
    );
    let by_bike: [&[(u8, u8)]; 4] = [
        &[(3, 1), (3, 2)],
        &[(4, 2)],
        &[(5, 1), (5, 2), (6, 1)],
        &[(6, 2), (6, 3)],
    ];
    year.print(3, Some((4, 1)), &by_bike);
    year.print(
        4,
        None,
        &[&[(2, 1), (2, 2)], &[(9, 1)], &[(16, 1), (16, 2)]],
    );
    year.review.cover.photo = Some(of_day(8, 5, 3));
    // A book for the family has no such page.
    let counts = kind != ReviewKind::Family;
    year.review.numbers.photo = counts.then(|| of_day(2, 20, 3));
    year.told = told_of(&year.review, &year.outline, &year.input, &year.named);
    for chapter in 0..year.review.chapters.len() {
        tell(&mut year.review, &year.told, chapter, |_| true);
    }
    year
}

fn ski(id: u128, day: u8) -> ReviewTour {
    tour(id, Activity::SkiTour, date(2, day), [km(100.0), km(101.0)])
}

/// Lying or standing, and each lighter than the one before.
pub fn known(month: u8, day: u8, n: u8, chapter: usize) -> CalendarPhoto {
    let size = match n % 3 {
        0 => (3000, 4000),
        _ => (4000, 3000),
    };
    let tone = usize::from(day + n);
    CalendarPhoto {
        taken: Some(at(date(month, day), 480 + 30 * i64::from(n))),
        weight: 1.0 - f32::from(n) / 10.0 - f32::from(day) / 1_000.0,
        months: vec![chapter],
        tones: vec![TONES[tone % 4], TONES[(tone + 1) % 4]],
        ..sized(size)
    }
}

impl Finished {
    /// Adds a chapter of these days, each with what was recorded on it. On each was a peak
    /// and a village, where its photos were taken in turn.
    fn chapter(&mut self, kind: ChapterKind, days: &[(Date, DayKind, &[u128])]) {
        let days = days.iter().map(|&(date, what, recorded)| {
            let (month, day) = (u8::from(date.month()), date.day());
            let on_peak = peak(&format!("Kogel {day}"), km(100.0), Some(2_000));
            let village = town(&format!("Dorf {day}"), km(100.0));
            let photos: Vec<Uuid> = (1..=ALL).map(|n| of_day(month, day, n)).collect();
            for (n, id) in (1..).zip(&photos) {
                let taken = at(date, 480 + 30 * n);
                self.input
                    .photos
                    .push(photo(id.as_u128(), taken, Some(km(100.0))));
                let strip = match n % 2 {
                    1 => told_place(&on_peak),
                    _ => village.name.clone(),
                };
                self.named.strip.insert(*id, strip);
            }
            self.named.days.push((date, vec![on_peak, village]));
            let recorded = recorded.iter().map(|id| Uuid::from_u128(*id));
            let (flights, tours) = recorded.partition(|_| what == DayKind::Flight);
            OutlineDay {
                date,
                what,
                tours,
                flights,
                photos,
                ticked: true,
            }
        });
        let days = days.collect();
        let number = self.outline.chapters.len() as u128;
        self.outline.chapters.push(Chapter {
            id: Uuid::from_u128(number),
            kind,
            title: format!("Titel {number}"),
            keywords: "Eis mit Oma".into(),
            ticked: true,
            own_title: false,
            days,
        });
    }

    /// Prints a chapter of the outline, by its number, with the photos by day and number.
    fn print(&mut self, number: usize, opener: Option<(u8, u8)>, pages: &[&[(u8, u8)]]) {
        let chapter = &self.outline.chapters[number - 1];
        let month = u8::from(chapter.days[0].date.month());
        let place = self.review.chapters.len();
        for day in chapter.days.iter().filter(|day| day.ticked) {
            for n in 1..=KNOWN {
                let day = day.date.day();
                let photo = known(month, day, n, place);
                self.review.photos.insert(of_day(month, day, n), photo);
            }
        }
        let pages = pages.iter().enumerate().map(|(at, photos)| PhotoPage {
            cut: Cut::of(photos.len())[0],
            photos: photos
                .iter()
                .map(|(day, n)| Some(of_day(month, *day, *n)))
                .collect(),
            date: String::new(),
            place: String::new(),
            values: String::new(),
            cut_picked: false,
            own_place: None,
            made_as: MadeAs::Page(at),
        });
        self.review.chapters.push(ReviewChapter {
            number,
            title: chapter.title.clone(),
            text: "Geheimtext".into(),
            opener: opener.map(|(day, n)| of_day(month, day, n)),
            pages: pages.collect(),
            month: matches!(chapter.kind, ChapterKind::Month { .. }),
            ..ReviewChapter::default()
        });
    }

    /// Adds a photo the user found, of any time.
    pub fn find(&mut self, id: u128, taken: Option<LocalTime>) -> Uuid {
        let id = Uuid::from_u128(id);
        let photo = CalendarPhoto {
            taken,
            months: Vec::new(),
            ..known(1, 1, 1, 0)
        };
        self.review.photos.insert(id, photo);
        id
    }

    /// Date, place and values below each page of a chapter, told once more.
    pub fn strips(&self, chapter: usize) -> Vec<[String; 3]> {
        let mut review = self.review.clone();
        tell(&mut review, &self.told, chapter, |_| true);
        let pages = review.chapters.swap_remove(chapter).pages.into_iter();
        pages
            .map(|page| [page.date, page.place, page.values])
            .collect()
    }
}
