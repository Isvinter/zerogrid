use core_track::Activity;

use super::*;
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
