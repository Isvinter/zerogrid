//! From where to where a day went.

use std::collections::BTreeSet;

use super::*;

const TOWNS: [(&str, f64); 3] = [
    ("Musterstadt", AWAY),
    ("Beispielau", AWAY + 9.0),
    ("Musterdorf", AWAY + 87.0),
];

/// The towns of a day by its photos: by which tour each was taken, 0 for none, and how
/// far from home. The first tour is always there.
fn told(standing: Standing, photos: &[(u128, f64)]) -> String {
    let mut made = Made::new(ChapterKind::Group);
    made.chapter.keywords = "Eis".into();
    made.day(date(5, 1), BIKE);
    let ids: BTreeSet<u128> = photos.iter().map(|(tour, _)| *tour).collect();
    for id in ids.into_iter().filter(|id| *id > 1).chain([1]) {
        made.tour(ReviewTour {
            standing: if id == 1 { standing } else { Standing::Counts },
            ..ride(id, 1, 9e3, 90.0)
        });
    }
    let there = TOWNS.iter();
    let there = there.filter(|(_, far)| photos.iter().any(|(_, at)| (at - far).abs() < 5.0));
    made.places(there.map(|(name, far)| town(name, km(*far))).collect());
    for (at, (tour, far)) in photos.iter().enumerate() {
        let photo = photo(
            100 + at as u128,
            crate::review::testing::at(date(5, 1), 600),
            Some(km(*far)),
        );
        made.photos(match tour {
            0 => vec![photo],
            tour => on(*tour, vec![photo], &[*far]),
        });
    }
    let line = days(&made).pop().unwrap_or_default();
    line.trim_start_matches("1. Mai: mit dem Rad")
        .trim_start_matches("; ")
        .to_owned()
}

#[test]
fn a_way_is_told_by_the_photos_of_its_tour() {
    let way = "Orte: Musterstadt bis Beispielau";
    let there = [(1, AWAY), (1, AWAY + 8.0)];
    assert_eq!(told(Standing::Counts, &there), way);
    // In the evening somewhere else.
    let evening = [there[0], there[1], (0, AWAY + 87.0)];
    assert_eq!(told(Standing::Counts, &evening), way);
    // Partly by car nobody knows which part.
    assert_eq!(told(Standing::PartlyCar, &there), "bei Musterstadt");
}

/// A long break, and the evening of one ride is a recording of its own.
#[test]
fn a_ride_in_two_recordings_is_one_way() {
    // The first one from here to there, the second from so far on and so much later.
    let of = |on_from: f64, second: ReviewTour| {
        let mut made = Made::new(ChapterKind::Group);
        made.chapter.keywords = "Eis".into();
        let line = |from: f64, to: f64| {
            let point = |far| LinePoint {
                at: km(far),
                ele: None,
                time: None,
            };
            vec![point(from), point(to)]
        };
        made.day(date(5, 1), BIKE)
            .tour(ReviewTour {
                start: at(date(5, 1), 900),
                line: line(on_from, AWAY + 87.0),
                ..second
            })
            .tour(ReviewTour {
                line: line(AWAY, AWAY + 9.0),
                ..ride(1, 1, 9e3, 90.0)
            })
            .places(vec![
                pass("Beispieljoch", km(AWAY + 50.0), None),
                town("Musterstadt", km(AWAY)),
                town("Beispielau", km(AWAY + 9.0)),
                town("Musterdorf", km(AWAY + 87.0)),
            ]);
        let photos = [
            (1, AWAY),
            (1, AWAY + 9.0),
            (2, AWAY + 50.0),
            (2, AWAY + 87.0),
        ];
        for ((tour, far), id) in photos.into_iter().zip(100..) {
            let photo = photo(id, at(date(5, 1), 500 + id as i64), Some(km(far)));
            made.photos(on(tour, vec![photo], &[far]));
        }
        days(&made).pop().unwrap()
    };
    let way =
        |to: &str| format!("1. Mai: mit dem Rad; Pass Beispieljoch; Orte: Musterstadt bis {to}");
    let second = || ride(2, 1, 9e4, 900.0);
    assert_eq!(of(AWAY + 9.0, second()), way("Musterdorf"));
    // Nobody recorded some of the way.
    assert_eq!(of(AWAY + 30.0, second()), way("Musterdorf"));
    // Much of it: who knows how they got there.
    assert_eq!(of(AWAY + 40.0, second()), way("Beispielau"));
    // Another sport, or partly by car.
    let hike = ReviewTour {
        activity: Activity::Hike,
        ..second()
    };
    let both = way("Beispielau").replace("Rad;", "Rad, Wanderung;");
    assert_eq!(of(AWAY + 9.0, hike), both);
    let by_car = ReviewTour {
        standing: Standing::PartlyCar,
        ..second()
    };
    // Then nobody knows how they came over the pass either.
    let without = way("Beispielau").replace("Pass Beispieljoch; ", "");
    assert_eq!(of(AWAY + 9.0, by_car), without);
}

#[test]
fn one_town_is_no_way() {
    let bei = "bei Musterstadt";
    assert_eq!(told(Standing::Counts, &[(1, AWAY), (1, AWAY + 1.0)]), bei);
    let evening = [(1, AWAY), (0, AWAY + 87.0)];
    assert_eq!(told(Standing::Counts, &evening), bei);
    // There and back.
    let back = [(1, AWAY), (1, AWAY + 9.0), (1, AWAY)];
    assert_eq!(told(Standing::Counts, &back), bei);
    // Two tours, each at its own town.
    let two = [(1, AWAY), (2, AWAY + 9.0)];
    assert_eq!(told(Standing::Counts, &two), bei);
}

#[test]
fn a_town_far_from_the_tour_is_not_told() {
    assert_eq!(told(Standing::Counts, &[(0, AWAY + 87.0)]), "");
    // Near it, it is.
    assert_eq!(told(Standing::Counts, &[(0, AWAY)]), "bei Musterstadt");
}

#[test]
fn a_day_without_a_recording_is_told_by_its_first_town() {
    let mut made = Made::new(ChapterKind::Group);
    made.chapter.keywords = "Eis".into();
    made.day(date(5, 1), DayKind::Away).places(
        TOWNS
            .iter()
            .map(|(name, far)| town(name, km(*far)))
            .collect(),
    );
    assert_eq!(days(&made), ["1. Mai: unterwegs; bei Musterstadt"]);
}

/// The line of a day of its own with these towns and photos, both by how far from home.
fn alone(what: DayKind, towns: &[f64], photos: &[(PhotoFrom, f64)]) -> Made {
    let mut made = Made::new(ChapterKind::Group);
    made.chapter.keywords = "Eis".into();
    let there = TOWNS.iter().filter(|(_, far)| towns.contains(far));
    made.day(date(5, 1), what)
        .places(there.map(|(name, far)| town(name, km(*far))).collect());
    let photos = photos
        .iter()
        .zip(100..)
        .map(|((from, far), id)| ReviewPhoto {
            from: *from,
            ..photo(id, at(date(5, 1), 600), Some(km(*far)))
        });
    made.photos(photos.collect());
    made
}

#[test]
fn a_flight_is_told_only_where_it_was() {
    let of = |towns: &[f64], photos: &[(PhotoFrom, f64)], far: f64| {
        let mut made = alone(DayKind::Flight, towns, photos);
        made.flight(flight(9, date(5, 1), km(far)));
        days(&made).pop()
    };
    // The evening in a city, far from the flight.
    let evening = [(PhotoFrom::None, AWAY + 87.0)];
    assert_eq!(of(&[AWAY + 87.0], &evening, AWAY), None);
    let near = Some("1. Mai: mit dem Gleitschirm; bei Musterstadt".to_owned());
    assert_eq!(of(&[AWAY], &[(PhotoFrom::None, AWAY)], AWAY + 4.0), near);
    // By a photo from it, also if the line is not near or there is none.
    let by = PhotoFrom::Flight(uuid::Uuid::from_u128(9));
    let both = [evening[0], (by, AWAY + 1.0)];
    assert_eq!(of(&[AWAY, AWAY + 87.0], &both, AWAY + 30.0), near);
}

#[test]
fn a_day_in_the_mountains_is_told_only_where_all_of_it_was() {
    let of = |towns: &[f64], photos: &[f64]| {
        let photos: Vec<_> = photos.iter().map(|far| (PhotoFrom::None, *far)).collect();
        days(&alone(DayKind::Mountains, towns, &photos)).pop()
    };
    let (there, city) = (AWAY, AWAY + 87.0);
    let near = Some("1. Mai: in den Bergen; bei Musterstadt".to_owned());
    assert_eq!(of(&[there], &[there, there + 4.0]), near);
    // The morning in a city, then the mountains, where no town is near.
    assert_eq!(of(&[city], &[city, there]), None);
    assert_eq!(of(&[there, city], &[city, there]), None);
    // Nor if some of it was at home.
    assert_eq!(of(&[there], &[0.0, there]), None);
}
