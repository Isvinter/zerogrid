use core_track::Activity;

use super::*;
use crate::review::ReviewPhoto;
use crate::review::edit::testing::lose_values;
use crate::review::testing::*;

fn near(found: Option<[f64; 2]>, place: [f64; 2]) -> bool {
    found.is_some_and(|at| (at[0] - place[0]).abs() < 1e-6 && (at[1] - place[1]).abs() < 1e-6)
}

#[test]
fn nothing_with_a_place_is_no_home() {
    assert_eq!(home(&ReviewInput::default()), None);
    let mut input = ReviewInput::default();
    input.photos.push(photo(1, at(date(5, 1), 600), None));
    let mut no_line = tour(2, Activity::Bike, date(5, 1), [HOME, HOME]);
    no_line.line.clear();
    input.tours.push(no_line);
    let nowhere = Some([f64::NAN, 11.0]);
    input.photos.push(photo(3, at(date(5, 1), 600), nowhere));
    assert_eq!(home(&input), None);
}

#[test]
fn a_day_with_many_photos_counts_as_much_as_the_begin_of_one_tour() {
    let mut input = ReviewInput {
        photos: views(1, date(5, 1), 50, "Meer", km(300.0)),
        ..ReviewInput::default()
    };
    let to = [HOME, km(300.0)];
    input.tours.push(tour(1, Activity::Bike, date(5, 2), to));
    input.tours.push(tour(2, Activity::Bike, date(5, 2), to));
    assert!(near(home(&input), HOME));
    // Two more days there: three against two.
    input
        .photos
        .extend(views(101, date(5, 2), 1, "Meer", km(300.0)));
    input
        .photos
        .extend(views(201, date(5, 3), 1, "Meer", km(300.0)));
    let found = home(&input).unwrap();
    assert!((found[0] - km(300.0)[0]).abs() <= 0.01);
}

#[test]
fn of_equal_fields_the_one_furthest_south_west_is_home() {
    let places = [[48.03, 11.01], [48.01, 11.03], [48.01, 11.01]];
    for turn in 0..3 {
        let mut input = ReviewInput::default();
        for i in 0..3 {
            let place = Some(places[(i + turn) % 3]);
            input
                .photos
                .push(photo(i as u128, at(date(5, 1), 600), place));
        }
        assert!(near(home(&input), [48.01, 11.01]), "{turn}");
    }
}

#[test]
fn south_and_west_of_zero_fields_are_as_large() {
    let mut input = ReviewInput::default();
    let places = [[-0.005, -0.005], [-0.015, -0.015], [0.005, 0.005]];
    for (i, place) in places.into_iter().enumerate() {
        let taken = at(date(5, 1 + i as u8), 600);
        input.photos.push(photo(i as u128, taken, Some(place)));
    }
    assert!(near(home(&input), [-0.01, -0.01]));
}

#[test]
fn away_is_further_than_15_km() {
    assert!(!is_away(Some(HOME), km(14.9)) && is_away(Some(HOME), km(15.1)));
    // Across 180 degrees it is not far.
    assert!(!is_away(Some([-17.0, 179.99]), [-17.0, -179.99]));
}

/// A photo at a place on each of so many days from a day of 2030 on.
fn days_at(id: u128, from: Date, count: i64, place: [f64; 2]) -> Vec<ReviewPhoto> {
    let day = |i| from + time::Duration::days(i);
    (0..count)
        .map(|i| photo(id + i as u128, at(day(i), 700), Some(place)))
        .collect()
}

/// The same outside of the review: before it, or within it but not in it.
fn been(from: Date, count: i64, at: [f64; 2], within: bool) -> impl Iterator<Item = Been> {
    (0..count).map(move |i| Been {
        day: from + time::Duration::days(i),
        at,
        begin: false,
        within,
    })
}

fn is_at(input: &ReviewInput, place: [f64; 2]) -> bool {
    !is_away(home(input), place)
}

/// Six days of photos at home and ten at a beach.
fn beach() -> ReviewInput {
    let mut input = ReviewInput {
        photos: days_at(1, date(8, 1), 10, km(300.0)),
        ..ReviewInput::default()
    };
    input.photos.extend(days_at(101, date(3, 1), 6, HOME));
    input
}

#[test]
fn a_long_holiday_is_not_home_if_the_years_beside_tell() {
    let mut input = beach();
    assert!(is_at(&input, km(300.0)));
    let last_year = Date::from_calendar_date(2029, time::Month::May, 1).unwrap();
    input.around = been(last_year, 9, HOME, false).collect();
    assert!(is_at(&input, HOME));
    // The begin of a tour counts as a day with photos does.
    input.around.iter_mut().for_each(|been| {
        been.day = last_year;
        been.begin = true;
    });
    assert!(is_at(&input, HOME));
    // Photos of one day do not.
    input.around.iter_mut().for_each(|been| been.begin = false);
    assert!(is_at(&input, km(300.0)));
}

#[test]
fn who_moved_lives_where_the_review_is_from() {
    let mut input = ReviewInput {
        photos: days_at(1, date(3, 1), 20, km(200.0)),
        ..ReviewInput::default()
    };
    let last_year = Date::from_calendar_date(2029, time::Month::March, 1).unwrap();
    input.around = been(last_year, 39, HOME, false).collect();
    assert!(is_at(&input, km(200.0)));
    input.around.extend(been(date(12, 1), 2, HOME, false));
    assert!(is_at(&input, HOME));
}

/// So the days of the period count double, whether they are in the review or not, but none
/// of them twice.
#[test]
fn what_is_not_in_the_review_counts_as_much_if_it_is_of_its_time() {
    let mut input = beach();
    input.around = been(date(3, 1), 6, HOME, true).collect();
    assert!(is_at(&input, km(300.0)));
    input.around.extend(been(date(4, 1), 5, HOME, true));
    assert!(is_at(&input, HOME));
}

#[test]
fn home_is_unsure_if_another_place_is_nearly_as_strong() {
    let unsure = |here: i64, there: i64, away: f64| {
        let mut photos = days_at(1, date(3, 1), here, HOME);
        photos.extend(days_at(101, date(5, 1), there, km(away)));
        is_unsure(&ReviewInput {
            photos,
            ..ReviewInput::default()
        })
    };
    assert!(unsure(14, 10, 300.0) && unsure(10, 14, 300.0));
    assert!(!unsure(15, 10, 300.0) && !unsure(5, 0, 300.0));
    // That is home as well.
    assert!(!unsure(14, 10, 10.0) && unsure(14, 10, 18.0));
    assert!(!is_unsure(&ReviewInput::default()));
}

/// Where they begin is told beside the year then, and by their lines.
#[test]
fn tours_without_values_do_not_move_home() {
    let mut whole = ReviewInput {
        photos: days_at(1, date(3, 1), 10, HOME),
        ..ReviewInput::default()
    };
    // A hut from which the user sets out again and again, also before the year.
    for day in 1..=7 {
        let hut = [km(300.0); 2];
        let hike = tour(u128::from(day), Activity::Hike, date(7, day), hut);
        whole.tours.push(hike);
    }
    let last_year = Date::from_calendar_date(2029, time::Month::July, 1).unwrap();
    whole.around = been(last_year, 3, km(300.0), false).collect();
    whole.around.iter_mut().for_each(|been| been.begin = true);
    let before = (home(&whole), is_unsure(&whole));
    assert!(is_at(&whole, HOME));
    for part in 1..=3 {
        let mut without = whole.clone();
        lose_values(&mut without, |id| id % part == 0);
        assert!((home(&without), is_unsure(&without)) == before);
        let found = without.with_recordings_away();
        assert!((home(&found), is_unsure(&found)) == before, "{part}");
        assert!(found.around == whole.around);
    }
}
