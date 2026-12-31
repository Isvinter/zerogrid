use core_track::Activity::*;
use time::Duration;
use uuid::Uuid;

use crate::describe::Shows;
use crate::review::testing::numbers;
use crate::review::testing::*;
use crate::review::*;
use crate::when::LocalTime;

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

/// Hikes, each on a day of August and at one place, with two photos.
fn hikes(days: &[(u8, f64)]) -> ReviewInput {
    let mut input = at_home();
    for &(day, north) in days {
        let hike = tour(day.into(), Hike, date(8, day), [km(north); 2]);
        add_tour(&mut input, hike, 2);
    }
    input
}

/// A photo of a day of August that shows nobody, so many minutes after midnight.
fn seen(day: u8, minute: i64, north: f64) -> ReviewPhoto {
    let id = 10_000 * u128::from(day) + minute as u128;
    photo(id, at(date(8, day), minute), Some(km(north)))
}

/// The journeys of two hikes 50 km away on the 3rd and another day, with these photos.
fn two_hikes(next: u8, photos: &[ReviewPhoto]) -> Vec<Vec<u8>> {
    let mut input = hikes(&[(3, 50.0), (next, 50.0)]);
    input.photos.extend_from_slice(photos);
    journeys(&outdoor(&input))
}

#[test]
fn far_away_two_days_are_a_journey_and_may_have_one_between() {
    let far = |days: &[u8]| {
        let days: Vec<_> = days
            .iter()
            .map(|&day| (day, 200.0 + f64::from(day)))
            .collect();
        journeys(&outdoor(&hikes(&days)))
    };
    assert!(far(&[3]).is_empty());
    assert_eq!(far(&[3, 4]), [[3, 4]]);
    assert_eq!(far(&[3, 5, 7]), [[3, 5, 7]]);
    assert!(far(&[3, 6]).is_empty());
}

#[test]
fn without_a_proof_both_days_have_to_be_further_than_150_km() {
    let at = |a, b| journeys(&outdoor(&hikes(&[(3, a), (4, b)])));
    assert_eq!(at(150.1, 150.1), [[3, 4]]);
    assert!(at(149.9, 150.1).is_empty() && at(150.1, 149.9).is_empty());
}

#[test]
fn three_days_in_a_row_are_a_journey_but_two_are_day_trips() {
    let near = |days: &[u8]| {
        let days: Vec<_> = days.iter().map(|&day| (day, 50.0)).collect();
        journeys(&outdoor(&hikes(&days)))
    };
    assert!(near(&[3, 4]).is_empty());
    assert_eq!(near(&[3, 4, 5]), [[3, 4, 5]]);
    assert!(near(&[3, 5, 7]).is_empty());
    // The one after a day at an unknown place may be a day trip.
    assert_eq!(near(&[3, 4, 5, 7]), [[3, 4, 5]]);
    // They are single days then, which can be a group.
    let outline = outdoor(&hikes(&[(3, 50.0), (10, 50.0), (11, 50.0)]));
    assert_eq!(outline.chapters.len(), 1);
    assert_eq!(outline.chapters[0].kind, ChapterKind::Group);
}

#[test]
fn three_days_near_home_are_none() {
    let days = |north| hikes(&[(3, north), (4, north), (5, north)]);
    assert!(journeys(&outdoor(&days(14.9))).is_empty());
    assert_eq!(journeys(&outdoor(&days(15.1))), [[3, 4, 5]]);
}

#[test]
fn a_night_away_is_proved_from_21_to_5() {
    assert_eq!(two_hikes(4, &[seen(3, 21 * 60, 50.0)]), [[3, 4]]);
    assert!(two_hikes(4, &[seen(3, 21 * 60 - 1, 50.0)]).is_empty());
    assert_eq!(two_hikes(4, &[seen(4, 5 * 60 - 1, 50.0)]), [[3, 4]]);
    assert!(two_hikes(4, &[seen(4, 5 * 60, 50.0)]).is_empty());
    assert_eq!(two_hikes(5, &[seen(3, 22 * 60, 50.0)]), [[3, 5]]);
    // A recording proves it as well.
    let mut input = hikes(&[(3, 50.0), (4, 50.0)]);
    input.tours[0].line[1].time = Some(at(date(8, 3), 22 * 60));
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
}

#[test]
fn who_was_at_home_in_between_was_on_no_journey() {
    let far = || hikes(&[(3, 200.0), (5, 200.0)]);
    let with = |photos: &[ReviewPhoto]| {
        let mut input = far();
        input.photos.extend_from_slice(photos);
        journeys(&outdoor(&input))
    };
    assert_eq!(with(&[]), [[3, 5]]);
    assert!(with(&[seen(4, 700, 0.0)]).is_empty());
    assert!(with(&[seen(3, 1300, 14.9)]).is_empty());
    assert!(with(&[seen(5, 400, 0.0)]).is_empty());
    // Before and after it does not matter, and only a day does not tell when.
    assert_eq!(with(&[seen(3, 400, 0.0), seen(5, 1300, 0.0)]), [[3, 5]]);
    assert_eq!(with(&[seen(4, 0, 0.0)]), [[3, 5]]);
    // Not even a night away before helps.
    let night = [seen(3, 1300, 200.0), seen(4, 700, 0.0)];
    assert!(with(&night).is_empty());
    // A round from the front door is a proof, and also a drive that is left out.
    for standing in [Standing::Counts, Standing::LeftOut] {
        let mut input = far();
        let mut round = tour(50, Hike, date(8, 4), [HOME, HOME]);
        round.standing = standing;
        input.tours.push(round);
        assert!(journeys(&outdoor(&input)).is_empty());
    }
}

#[test]
fn a_second_camera_at_home_proves_nothing() {
    // While somebody was away until the evening, another one took photos at home.
    let evening = seen(4, 1200, 200.0);
    let days = [(3, 200.0), (4, 200.0), (5, 200.0)];
    let with = |photos: &[ReviewPhoto]| {
        let mut input = hikes(&days);
        input.photos.extend_from_slice(photos);
        input
    };
    let both = [evening, seen(4, 800, 0.0), seen(4, 1300, 0.0)];
    assert_eq!(journeys(&outdoor(&with(&both))), [[3, 4, 5]]);
    // Alone the later one is a proof.
    let input = with(&both[2..]);
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
    // A recording that ends at home always is.
    let mut input = with(&both);
    let mut back = tour(50, Hike, date(8, 4), [HOME, HOME]);
    (back.start, back.end) = (at(date(8, 4), 1260), at(date(8, 4), 1320));
    for point in &mut back.line {
        point.time = Some(back.start);
    }
    input.tours.push(back);
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
}

#[test]
fn a_journey_is_one_whoever_is_on_its_photos() {
    // Ten days far away, with somebody on every third.
    let mut input = at_home();
    for day in 1..=10 {
        let id = 100 * u128::from(day);
        let photos = match day % 3 {
            1 => people(id, date(8, day), 2, km(900.0)),
            _ => views(id, date(8, day), 2, "Kirche", km(900.0)),
        };
        input.photos.extend(photos);
    }
    for kind in [ReviewKind::Family, ReviewKind::Mixed] {
        assert_eq!(journeys(&outlined(&input, kind)), [[1, 4, 7, 10]]);
    }
    assert!(outdoor(&input).chapters.is_empty());

    // Seven hikes far away, with somebody known on some.
    let days: Vec<_> = (1..=7).map(|day| (day, 500.0)).collect();
    let mut input = hikes(&days);
    let known = [1 << 100, 2 << 100].map(Uuid::from_u128);
    for photo in &mut input.photos {
        if [1, 4, 7].contains(&(photo.offer.id.as_u128() / 100)) {
            photo.offer.persons = known.to_vec();
        }
    }
    let family = outlined(&input, ReviewKind::Family);
    assert_eq!(journeys(&family), [[1, 4, 7]]);
    assert_eq!(numbers(&family.chapters[0].days[1].tours), [4]);
    for kind in [ReviewKind::Outdoor, ReviewKind::Mixed] {
        let days = journeys(&outlined(&input, kind));
        assert_eq!(days, [[1, 2, 3, 4, 5, 6, 7]]);
    }
}

#[test]
fn days_in_a_city_keep_a_journey_of_hikes_together() {
    let mut input = hikes(&[(3, 200.0), (6, 200.0)]);
    assert!(journeys(&outdoor(&input)).is_empty());
    for day in [4, 5] {
        input.photos.push(seen(day, 700, 200.0));
    }
    assert_eq!(journeys(&outdoor(&input)), [[3, 6]]);
}

#[test]
fn rides_from_different_places_do_not_tear_a_journey() {
    let mut input = by_bike(&[(3, 200.0, 200.0), (4, 230.0, 230.0)]);
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
    // By bike a photo at home of somebody else does not matter.
    input = by_bike(&[(3, 0.0, 80.0), (6, 80.0, 0.0)]);
    input.photos.push(seen(4, 700, 0.0));
    input.photos.push(seen(5, 700, 80.0));
    assert_eq!(journeys(&outdoor(&input)), [[3, 6]]);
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
fn a_journey_has_four_photos_of_use() {
    let mut input = by_bike(&[(3, 0.0, 80.0), (4, 80.0, 0.0)]);
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
    // Two of a burst are one.
    let last = input.photos.len() - 1;
    let before = input.photos[last - 1].offer.taken.0;
    let taken = input.photos[last].offer.taken;
    input.photos[last].offer.taken = LocalTime(before + 1000);
    let outline = outdoor(&input);
    assert!(outline.chapters.is_empty());
    assert_eq!(numbers(&outline.between), [1, 2]);
    input.photos[last].offer.taken = taken;
    input.photos[last].offer.shows = Some(Shows::Other);
    assert!(outdoor(&input).chapters.is_empty());
}

#[test]
fn a_journey_over_new_year_has_its_days_of_the_period() {
    let mut input = at_home();
    for (id, day) in (1..).zip([30, 31]) {
        let hike = tour(id, SkiTour, date(12, day), [km(200.0); 2]);
        add_tour(&mut input, hike, 2);
    }
    let next_year = date(12, 31).next_day().unwrap();
    for days in 0..3 {
        let day = next_year + Duration::days(days);
        let hike = tour(10 + days as u128, SkiTour, day, [km(200.0); 2]);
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
        // The night at a campsite 20 km from there.
        point(5, 540, 90.0),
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

    // Without photos the middle one is a day all the same. The recording stands with
    // the first day that is in the chapter.
    let known = [1 << 100, 2 << 100].map(Uuid::from_u128);
    input
        .photos
        .retain(|photo| photo.offer.id.as_u128() / 100 != 4);
    input.photos.extend(people(510, date(8, 5), 2, km(100.0)));
    input.photos.extend(people(601, date(8, 4), 2, km(70.0)));
    let outline = outdoor(&input);
    assert_eq!(journeys(&outline), [[3, 4, 5]]);
    assert!(outline.between.is_empty());
    for photo in &mut input.photos {
        if photo.offer.id.as_u128() / 100 == 5 {
            photo.offer.persons = known.to_vec();
        }
    }
    let family = outlined(&input, ReviewKind::Family);
    assert_eq!(journeys(&family), [[4, 5]]);
    assert_eq!(numbers(&family.chapters[0].days[0].tours), [0; 0]);
    assert_eq!(numbers(&family.chapters[0].days[1].tours), [1]);
}

#[test]
fn a_recording_of_several_days_has_only_those_of_the_period() {
    let mut input = at_home();
    let mut whole = tour(1, Hike, date(8, 3), [km(200.0); 2]);
    whole.end = at(date(8, 6), 960);
    whole.line.clear();
    input.tours.push(whole);
    for day in 3..=6 {
        let views = views(u128::from(day) * 100, date(8, day), 2, "Himmel", km(200.0));
        let of = PhotoFrom::Tour(Uuid::from_u128(1));
        input.photos.extend(from(views, of));
    }
    let mut order = order(ReviewKind::Outdoor);
    order.to = date(8, 4);
    assert_eq!(journeys(&outline(&input, &order)), [[3, 4]]);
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
fn days_known_only_by_their_words_are_a_journey_if_they_are_three() {
    let of = |days: &[u8]| {
        let mut input = at_home();
        for &day in days {
            let mut views = views(u128::from(day) * 100, date(2, day), 3, "Skitour", HOME);
            for photo in &mut views {
                photo.place = None;
            }
            input.photos.extend(views);
        }
        input
    };
    assert!(journeys(&outdoor(&of(&[3, 4]))).is_empty());
    let mut three = of(&[3, 4, 5]);
    assert_eq!(journeys(&outdoor(&three)), [[3, 4, 5]]);
    let home = photo(1, at(date(2, 4), 1200), Some(HOME));
    three.photos.push(home);
    assert!(journeys(&outdoor(&three)).is_empty());
}

#[test]
fn a_recording_over_two_days_is_a_journey_wherever_it_is() {
    let long = |line: bool| {
        let mut input = hikes(&[(3, 50.0)]);
        input.tours[0].end = at(date(8, 4), 960);
        input.tours[0].line[1].time = Some(at(date(8, 4), 960));
        if !line {
            input.tours[0].line.clear();
        }
        let second = views(400, date(8, 4), 2, "Himmel", km(50.0));
        let of = PhotoFrom::Tour(input.tours[0].id);
        input.photos.extend(from(second, of));
        input
    };
    assert_eq!(journeys(&outdoor(&long(true))), [[3, 4]]);
    // Somebody else at home does not matter, nor a day without a point.
    let mut input = long(true);
    input.photos.push(seen(3, 1300, 0.0));
    assert_eq!(journeys(&outdoor(&input)), [[3, 4]]);
    input.tours[0].end = at(date(8, 8), 960);
    input.tours[0].line[1].time = Some(at(date(8, 8), 960));
    for photo in &mut input.photos {
        if photo.offer.id.as_u128() / 100 == 4 {
            photo.offer.taken = at(date(8, 8), 600 + (photo.offer.id.as_u128() % 2) as i64 * 10);
        }
    }
    assert_eq!(journeys(&outdoor(&input)), [[3, 8]]);
    let mut nowhere = long(false);
    for photo in &mut nowhere.photos {
        if photo.from != PhotoFrom::None {
            photo.place = None;
        }
    }
    assert_eq!(journeys(&outdoor(&nowhere)), [[3, 4]]);
    // Who forgot to stop it at home was on none.
    let mut at_home = long(true);
    for point in &mut at_home.tours[0].line {
        point.at = HOME;
    }
    assert!(journeys(&outdoor(&at_home)).is_empty());
}

#[test]
fn a_photo_long_after_its_tour_proves_the_night() {
    let evening = |minute| {
        let mut late = seen(3, minute, 50.0);
        late.from = PhotoFrom::Tour(Uuid::from_u128(3));
        two_hikes(4, &[late])
    };
    assert_eq!(evening(22 * 60), [[3, 4]]);
    assert!(evening(20 * 60).is_empty());
}

#[test]
fn a_recording_that_knows_only_its_day_proves_nothing_of_the_night() {
    let mut input = hikes(&[(3, 50.0), (4, 50.0)]);
    let second = &mut input.tours[1];
    (second.start, second.end) = (at(date(8, 4), 0), at(date(8, 4), 0));
    for point in &mut second.line {
        point.time = None;
    }
    assert!(journeys(&outdoor(&input)).is_empty());
    // Neither that somebody was at home.
    let mut input = hikes(&[(3, 200.0), (5, 200.0)]);
    let mut round = tour(50, Hike, date(8, 4), [HOME, HOME]);
    (round.start, round.end) = (at(date(8, 4), 0), at(date(8, 4), 0));
    input.tours.push(round);
    assert_eq!(journeys(&outdoor(&input)), [[3, 5]]);
}

#[test]
fn a_photo_on_a_day_without_a_point_does_not_tear_a_recording() {
    let mut input = hikes(&[(3, 50.0)]);
    let long = &mut input.tours[0];
    long.end = at(date(8, 7), 960);
    long.line[1].time = Some(long.end);
    let of = PhotoFrom::Tour(long.id);
    let last = views(700, date(8, 7), 2, "Himmel", km(50.0));
    input.photos.extend(from(last, of));
    assert_eq!(journeys(&outdoor(&input)), [[3, 7]]);
    input.photos.push(seen(5, 700, 50.0));
    assert_eq!(journeys(&outdoor(&input)), [[3, 7]]);
}
