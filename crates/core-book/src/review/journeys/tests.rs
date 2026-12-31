use core_track::Activity::*;
use time::Duration;
use uuid::Uuid;

use crate::review::testing::*;
use crate::review::*;

/// Bike tours, each on a day of August and from so many kilometres to so many, with
/// two photos.
fn by_bike(tours: &[(u8, f64, f64)]) -> ReviewInput {
    let mut input = at_home();
    for (id, &(day, from, to)) in (1..).zip(tours) {
        let tour = tour(id, Bike, date(8, day), [km(from), km(to)]);
        add_tour(&mut input, tour, 2);
    }
    input
}

fn outdoor(input: &ReviewInput) -> Outline {
    outlined(input, ReviewKind::Outdoor)
}

/// The days of each journey.
fn journeys(outline: &Outline) -> Vec<Vec<u8>> {
    let journeys = outline.chapters.iter();
    let journeys = journeys.filter(|chapter| chapter.kind == ChapterKind::Journey);
    let days = |chapter: &Chapter| dates(chapter).iter().map(|date| date.day()).collect();
    journeys.map(days).collect()
}

#[test]
fn a_journey_by_bike_goes_on_within_8_km_of_where_it_ended() {
    let next = |from| journeys(&outdoor(&by_bike(&[(3, 0.0, 80.0), (4, from, 150.0)])));
    assert_eq!(next(87.9), [[3, 4]]);
    assert!(next(88.1).is_empty());
}

#[test]
fn a_journey_by_bike_may_rest_for_two_days() {
    let after = |day| journeys(&outdoor(&by_bike(&[(3, 0.0, 80.0), (day, 80.0, 0.0)])));
    assert_eq!(after(5), [[3, 5]]);
    assert_eq!(after(6), [[3, 6]]);
    assert!(after(7).is_empty());
}

#[test]
fn rounds_from_home_are_no_journey_however_far_they_go() {
    let rounds: Vec<_> = (1..=9).map(|day| (day, 0.0, 0.0)).collect();
    assert!(journeys(&outdoor(&by_bike(&rounds))).is_empty());
    // The first day away does not reach back to them.
    let away = [(1, 0.0, 0.0), (2, 0.0, 60.0), (3, 60.0, 0.0), (4, 0.0, 0.0)];
    assert_eq!(journeys(&outdoor(&by_bike(&away))), [[2, 3]]);
}

#[test]
fn a_night_away_is_further_than_15_km_from_home() {
    let night = |at| journeys(&outdoor(&by_bike(&[(3, 0.0, at), (4, at, 0.0)])));
    assert!(night(14.9).is_empty());
    assert_eq!(night(15.1), [[3, 4]]);
}

#[test]
fn other_days_away_may_have_one_day_between() {
    let hikes = |days: &[u8]| {
        let mut input = at_home();
        for (id, &day) in (1..).zip(days) {
            // Not where the last one ended.
            let place = km(50.0 + 20.0 * id as f64);
            add_tour(&mut input, tour(id, Hike, date(8, day), [place, place]), 1);
        }
        journeys(&outdoor(&input))
    };
    assert!(hikes(&[3]).is_empty());
    assert_eq!(hikes(&[3, 4]), [[3, 4]]);
    assert_eq!(hikes(&[3, 5, 7]), [[3, 5, 7]]);
    assert!(hikes(&[3, 6]).is_empty());
}

#[test]
fn other_days_are_away_further_than_15_km() {
    let at = |north| {
        let mut input = at_home();
        for day in [3, 4] {
            let hike = tour(day.into(), Hike, date(8, day), [km(north); 2]);
            add_tour(&mut input, hike, 1);
        }
        journeys(&outdoor(&input))
    };
    assert!(at(14.9).is_empty());
    assert_eq!(at(15.1), [[3, 4]]);
}

#[test]
fn a_day_of_rest_with_photos_belongs_to_the_journey() {
    let mut input = by_bike(&[
        (3, 0.0, 80.0),
        (4, 80.0, 160.0),
        (6, 160.0, 90.0),
        (7, 90.0, 0.0),
    ]);
    input
        .photos
        .extend(views(5000, date(8, 5), 4, "Zelt", km(160.0)));
    // Two hours later at the harbour: no photo for a book of tours.
    input.photos.extend(people(6000, date(8, 6), 4, km(90.0)));
    let outline = outdoor(&input);
    assert_eq!(journeys(&outline), [[3, 4, 5, 6, 7]]);
    let days = &outline.chapters[0].days;
    assert_eq!(days[2].what, DayKind::Outdoors);
    assert_eq!(numbers(&days[2].photos), [5000, 5001, 5002, 5003]);
    assert_eq!(days[3].what, DayKind::Tour(Bike));
    assert_eq!(numbers(&days[3].photos), [300, 301]);
    assert!(outline.between.is_empty());
    // For all the family's book those are in it, too.
    let mixed = outlined(&input, ReviewKind::Mixed);
    assert_eq!(mixed.chapters[0].days[3].photos.len(), 6);
    assert_eq!(mixed.chapters[0].days[3].what, DayKind::Tour(Bike));
}

#[test]
fn what_was_done_at_home_on_a_day_of_the_journey_is_no_part_of_it() {
    let mut input = by_bike(&[(3, 0.0, 80.0), (4, 80.0, 0.0)]);
    input.tours.push(tour(50, Hike, date(8, 3), [HOME, HOME]));
    // Nobody knows where this one was, so it was on the way.
    let mut unknown = tour(51, Hike, date(8, 4), [HOME, HOME]);
    unknown.line.clear();
    input.tours.push(unknown);
    let outline = outdoor(&input);
    assert_eq!(numbers(&outline.between), [50]);
    assert_eq!(numbers(&outline.chapters[0].days[1].tours), [2, 51]);
}

#[test]
fn a_journey_without_a_photo_is_no_chapter() {
    let mut input = by_bike(&[(3, 0.0, 80.0), (4, 80.0, 0.0)]);
    let photos = input.photos.clone();
    input.photos.retain(|photo| photo.from == PhotoFrom::None);
    let outline = outdoor(&input);
    assert!(outline.chapters.is_empty());
    assert_eq!(numbers(&outline.between), [1, 2]);
    // One is enough.
    input.photos.push(photos.last().unwrap().clone());
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
}

#[test]
fn a_journey_over_new_year_has_its_days_of_the_period() {
    let mut input = at_home();
    for (id, day) in (1..).zip([30, 31]) {
        let hike = tour(id, SkiTour, date(12, day), [km(80.0); 2]);
        add_tour(&mut input, hike, 2);
    }
    let next_year = date(12, 31).next_day().unwrap();
    for days in 0..3 {
        let day = next_year + Duration::days(days);
        let hike = tour(10 + days as u128, SkiTour, day, [km(80.0); 2]);
        add_tour(&mut input, hike, 2);
    }
    let this_year = outdoor(&input);
    assert_eq!(journeys(&this_year), [[30, 31]]);
    assert!(this_year.between.is_empty());
    let mut order = order(ReviewKind::Outdoor);
    (order.from, order.to) = (next_year, next_year + Duration::days(364));
    assert_eq!(journeys(&outline(&input, &order)), [[1, 2, 3]]);
    // One day in the period is not enough.
    order.from = next_year + Duration::days(2);
    assert!(journeys(&outline(&input, &order)).is_empty());
}

#[test]
fn a_tour_over_midnight_is_one_day() {
    let mut input = at_home();
    let mut night = tour(1, Hike, date(8, 3), [km(50.0); 2]);
    (night.start, night.end) = (at(date(8, 3), 1300), at(date(8, 4), 200));
    input.tours.push(night);
    let mut views = views(100, date(8, 3), 12, "Himmel", km(50.0));
    for (i, photo) in (0..).zip(&mut views) {
        photo.offer.taken = at(date(8, 3), 1380 + 10 * i);
        photo.from = PhotoFrom::Tour(Uuid::from_u128(1));
    }
    input.photos.extend(views);
    let outline = outdoor(&input);
    assert_eq!(outline.chapters.len(), 1);
    assert_eq!(dates(&outline.chapters[0]), [date(8, 3)]);
    assert_eq!(outline.chapters[0].days[0].photos.len(), 12);
}

#[test]
fn a_recording_of_several_days_is_a_journey() {
    let mut input = at_home();
    let mut whole = tour(1, Bike, date(8, 3), [HOME, km(100.0)]);
    whole.end = at(date(8, 5), 960);
    let point = |day, minute, north| LinePoint {
        at: km(north),
        ele: None,
        time: Some(at(date(8, day), minute)),
    };
    whole.line = vec![
        point(3, 540, 0.0),
        point(3, 1000, 50.0),
        point(4, 540, 50.0),
        point(4, 1000, 70.0),
        point(5, 540, 70.0),
        point(5, 960, 100.0),
    ];
    input.tours.push(whole);
    for day in 3..=5 {
        let views = views(u128::from(day) * 100, date(8, day), 2, "Himmel", km(60.0));
        let of = PhotoFrom::Tour(Uuid::from_u128(1));
        input.photos.extend(from(views, of));
    }
    let outline = outdoor(&input);
    assert_eq!(journeys(&outline), [[3, 4, 5]]);
    let days = &outline.chapters[0].days;
    assert_eq!(numbers(days.iter().flat_map(|day| &day.tours)), [1]);
    assert!(days.iter().all(|day| day.photos.len() == 2));
    assert!(days.iter().all(|day| day.what == DayKind::Tour(Bike)));
}

#[test]
fn a_city_away_is_a_journey_for_the_family_only() {
    let mut input = at_home();
    for day in [3, 4] {
        input
            .photos
            .extend(people(u128::from(day) * 100, date(8, day), 2, km(300.0)));
    }
    assert!(outdoor(&input).chapters.is_empty());
    for kind in [ReviewKind::Family, ReviewKind::Mixed] {
        let outline = outlined(&input, kind);
        assert_eq!(journeys(&outline), [[3, 4]]);
        assert!(
            outline.chapters[0]
                .days
                .iter()
                .all(|day| day.what == DayKind::Away)
        );
    }
    // Not so near.
    for photo in &mut input.photos {
        photo.place = photo.place.map(|at| [at[0].min(km(14.9)[0]), at[1]]);
    }
    let outline = outlined(&input, ReviewKind::Family);
    assert!(journeys(&outline).is_empty());
    assert_eq!(titles_of(&outline), ["August"]);
}

#[test]
fn photos_without_a_place_are_of_the_journey_they_fall_into() {
    let mut input = at_home();
    let mut unknown = people(500, date(8, 4), 2, HOME);
    for photo in &mut unknown {
        photo.place = None;
    }
    for day in [3, 5] {
        let id = u128::from(day) * 100;
        input
            .photos
            .extend(people(id + 1000, date(8, day), 2, km(300.0)));
    }
    input.photos.extend(unknown);
    // This day somebody was at home, too.
    input.photos.extend(people(600, date(8, 5), 1, HOME));
    let outline = outlined(&input, ReviewKind::Family);
    assert_eq!(journeys(&outline), [[3, 4, 5]]);
    let days = &outline.chapters[0].days;
    assert!(days.iter().all(|day| day.what == DayKind::Away));
    assert_eq!(numbers(&days[1].photos), [500, 501]);
    assert_eq!(numbers(&days[2].photos), [1500, 1501]);
}

#[test]
fn days_known_only_by_their_words_are_a_journey_too() {
    let mut input = at_home();
    for day in [3, 4] {
        let mut views = views(u128::from(day) * 100, date(2, day), 3, "Skitour", HOME);
        for photo in &mut views {
            photo.place = None;
        }
        input.photos.extend(views);
    }
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
}
