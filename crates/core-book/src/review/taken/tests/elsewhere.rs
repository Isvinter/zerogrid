//! A day outdoors nobody recorded, with a tour far away on the same date.

use core_track::Activity;

use super::*;
use crate::review::telling::testing::Made;
use crate::review::testing::{at, at_home, km, tour, views};
use crate::review::{LinePoint, ReviewTour, Standing};

/// The tour that is far away.
const FAR: u128 = 9;

fn day() -> Date {
    date(2, 10)
}

fn with_values(tour: ReviewTour) -> ReviewTour {
    Made::with_values(tour, 12_000.0, 600.0)
}

fn far(day: Date) -> ReviewTour {
    with_values(tour(FAR, Activity::Hike, day, [km(300.0); 2]))
}

fn standing(standing: Standing) -> ReviewTour {
    ReviewTour {
        standing,
        ..far(day())
    }
}

fn on_three_days() -> ReviewTour {
    let mut long = far(date(2, 9));
    long.end = at(date(2, 11), 960);
    let point = |day| LinePoint {
        at: km(300.0),
        ele: None,
        time: Some(at(date(2, day), 700)),
    };
    long.line = [9, 10, 11].map(point).into();
    long
}

/// It belongs to the day it begins.
fn over_midnight() -> ReviewTour {
    let mut night = far(date(2, 9));
    night.end = at(day(), 300);
    night.line[1].time = Some(night.end);
    night
}

fn nobody_knows_where() -> ReviewTour {
    let mut nowhere = standing(Standing::PartlyCar);
    nowhere.line.clear();
    nowhere
}

/// The day in question, seen by so many photos with a place and as many without; and a tour in
/// May, as without one that counts there are no numbers at all.
fn year(photos: u128, far: Option<ReviewTour>) -> ReviewInput {
    let mut input = at_home();
    let skiing = |id| views(id, day(), photos, "Skitour", km(90.0));
    input.photos.extend(skiing(1_000));
    let mut nowhere = skiing(2_000);
    nowhere.iter_mut().for_each(|photo| photo.place = None);
    input.photos.extend(nowhere);
    let in_may = tour(1, Activity::Bike, date(5, 1), [km(40.0); 2]);
    input.tours.extend(far);
    input.tours.push(with_values(in_may));
    input
}

/// The day is in exactly one of the two numbers, whichever of its photos are in the book, and
/// the list says what the book says. Only if nobody knows where the day or the tour was, it is
/// taken for one of the tour, and is in no number if the tour does not count.
#[test]
fn a_day_outdoors_is_counted_once_whatever_is_left_of_its_photos() {
    let days = |days: &[u8]| -> Vec<Date> { days.iter().map(|day| date(2, *day)).collect() };
    let without_values = tour(FAR, Activity::Hike, day(), [km(300.0); 2]);
    // The days of it that count.
    let tours = [
        ("counts", Some(far(day())), days(&[10])),
        ("on three days", Some(on_three_days()), days(&[9, 10, 11])),
        ("since the day before", Some(over_midnight()), days(&[9])),
        ("the user leaves it out", Some(far(day())), days(&[])),
        ("left out", Some(standing(Standing::LeftOut)), days(&[])),
        ("partly car", Some(standing(Standing::PartlyCar)), days(&[])),
        ("nobody knows where", Some(nobody_knows_where()), days(&[])),
        ("without values", Some(without_values), days(&[])),
        ("none", None, days(&[])),
    ];
    let mut wrong = Vec::new();
    // Enough for a chapter, or one of the days that are in none.
    for (photos, (tour, far, counted)) in [12, 2]
        .into_iter()
        .flat_map(|photos| tours.iter().map(move |tour| (photos, tour)))
    {
        let input = year(photos, far.clone());
        let mut nowhere = input.clone();
        let of_day = nowhere.photos.iter_mut();
        let of_day = of_day.filter(|photo| photo.offer.taken.date() == day());
        of_day.for_each(|photo| photo.place = None);
        let ids = |first: u128| (first..first + photos).map(Uuid::from_u128);
        let (placed, all) = (ids(1_000), ids(1_000).chain(ids(2_000)));
        let (placed, all): (Vec<Uuid>, Vec<Uuid>) = (placed.collect(), all.collect());
        // Whether the day has a place, and the tour, if it is in the book at all.
        for (left, input, has_place, out) in [
            ("all photos", &input, true, &[][..]),
            ("no photo", &input, true, &all),
            ("only photos without a place", &input, true, &placed),
            ("no place was ever known", &nowhere, false, &[]),
            ("nor is any photo left", &nowhere, false, &all),
        ] {
            let in_book = far.as_ref().filter(|far| {
                let is_out = *tour == "the user leaves it out";
                !is_out && far.standing != Standing::LeftOut
            });
            let may_be_of_it = in_book.is_some_and(|far| !has_place || far.line.is_empty());
            let mut outline = outlined(input, ReviewKind::Outdoor);
            assert_eq!(outline.chapters.len(), usize::from(photos == 12));
            if *tour == "the user leaves it out" {
                if outline.chapters.is_empty() && outline.loose.is_empty() {
                    // The tour had the day when the list was made, so the list has none.
                    continue;
                }
                change(&mut outline, input, OutlineEdit::LeaveOut(between(FAR)));
            }
            outline.without.extend(out);
            let (without, printed) = photos::of_book(input, &outline);
            let page = numbers(&without, &printed);
            let recorded: usize = page.figures.last().unwrap().0.parse().unwrap();
            let is_told = page.unrecorded == "Dazu kommt 1 Tag draußen ohne Aufzeichnung.";
            let days = unrecorded_days(&printed, &without);
            if recorded != counted.len() + 1
                || is_told == (counted.contains(&day()) || may_be_of_it)
                || unrecorded_days(&outline, input) != days
            {
                wrong.push(format!("{tour}, {left}: {recorded}, {}", page.unrecorded));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
