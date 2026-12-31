//! Which recording a photo was taken on.

use core_book::review::Standing;

use super::*;

/// Photos of 10 June, each at its time and maybe a place.
fn photos<'a>(at: &'a [(&'a str, String, Option<[f64; 2]>)]) -> Vec<(&'a str, Says<'a>)> {
    let says = |taken: &'a str, place| Says {
        taken: Some(taken),
        place,
        ..Says::default()
    };
    at.iter()
        .map(|(name, taken, place)| (*name, says(taken, *place)))
        .collect()
}

/// A tour from 10 to 12 o'clock, and whether photos at these times are of it.
fn is_of_it(times: &[&str], place: Option<[f64; 2]>) -> Vec<bool> {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 120);
    let names: Vec<String> = (0..times.len()).map(|n| format!("{n}.jpg")).collect();
    let taken: Vec<_> = names
        .iter()
        .zip(times)
        .map(|(name, time)| (name.as_str(), at(time), place))
        .collect();
    let from = s.from(&photos(&taken));
    from.iter()
        .map(|from| match from {
            PhotoFrom::Tour(id) => *id == tour,
            _ => false,
        })
        .collect()
}

fn north([lat, lon]: [f64; 2], metres: f64) -> [f64; 2] {
    [lat + metres / M_PER_DEG, lon]
}

/// Where a walk is after so many hours.
fn after(hours: f64) -> [f64; 2] {
    north(HERE, hours * 4_000.0)
}

#[test]
fn without_a_place_a_photo_fits_15_minutes_around() {
    let times = ["09:44:59", "09:45:00", "11:00:00", "12:15:00", "12:15:01"];
    assert_eq!(is_of_it(&times, None), [false, true, true, true, false]);
}

#[test]
fn near_the_line_it_fits_90_minutes_around() {
    let times = ["08:29:59", "08:30:00", "11:00:00", "13:30:00", "13:30:01"];
    // Where the tour was at 11 o'clock, and where it began and ended.
    let [begin, middle, end] = [0.0, 1.0, 2.0].map(|hours| Some(beside(after(hours), 100.0)));
    let of_it = |place| is_of_it(&times, place);
    assert_eq!(of_it(begin), [false, true, false, false, false]);
    assert_eq!(of_it(middle), [false, true, true, true, false]);
    assert_eq!(of_it(end), [false, false, false, true, false]);
}

/// By bike 20 km to the north and back, from 10 to 12 o'clock.
fn round(s: &Setup) -> PhotoFrom {
    let start = utc("2026-06-10T08:00:00Z");
    let mut points = section(start, HERE, &[(20.0, 60)]);
    let mut back = points.clone();
    back.reverse();
    for (point, n) in back.iter_mut().zip(1..) {
        point.time_ms = Some(start + 60 * MINUTE + n * 10_000);
    }
    points.extend(back);
    PhotoFrom::Tour(s.import(Activity::Bike, points))
}

/// Who rides from the front door passes the garden, but is not in it an hour later.
#[test]
fn a_photo_at_home_during_a_round_is_not_of_it() {
    let s = Setup::new();
    let ride = round(&s);
    let (home, turn) = (Some(beside(HERE, 100.0)), Some(north(HERE, 20_000.0)));
    let times = [
        ("a.jpg", at("10:01:00"), home),
        ("b.jpg", at("11:00:00"), home),
        ("c.jpg", at("11:00:00"), turn),
        ("d.jpg", at("11:59:00"), home),
        ("e.jpg", at("12:30:00"), home),
        // The rider is just 1.2 km away 15 minutes before or after it, and then is not.
        ("f.jpg", at("10:18:00"), home),
        ("g.jpg", at("10:19:00"), home),
        ("h.jpg", at("11:41:00"), home),
        ("i.jpg", at("11:42:00"), home),
    ];
    let from = s.from(&photos(&times));
    let none = PhotoFrom::None;
    assert_eq!(from, [ride, none, ride, ride, ride, ride, none, none, ride]);
}

/// Half way out at 10:30, by a clock that is right, 6 minutes off, or an hour.
#[test]
fn on_the_way_a_wrong_clock_does_no_harm() {
    let s = Setup::new();
    let ride = round(&s);
    let place = Some(beside(north(HERE, 10_000.0), 100.0));
    let times = ["10:30:00", "10:24:00", "10:36:00", "09:30:00", "11:30:00"];
    let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"];
    let taken = names.into_iter().zip(times);
    let taken: Vec<_> = taken.map(|(name, time)| (name, at(time), place)).collect();
    assert_eq!(s.from(&photos(&taken)), [ride; 5]);
}

#[test]
fn near_the_line_is_1200_metres() {
    for (metres, fits) in [(1195.0, true), (-1195.0, true), (1205.0, false)] {
        let place = Some(beside(HERE, metres));
        // Farther away it is not of it, though it was taken meanwhile.
        let times = ["10:00:00", "09:00:00"];
        assert_eq!(is_of_it(&times, place), [fits, fits], "{metres}");
    }
}

#[test]
fn a_photo_with_only_a_day_is_of_none() {
    let s = Setup::new();
    // From midnight on, which is what the day of a photo counts as.
    s.walk("2026-06-09T22:00:00Z", 120);
    s.folder("a", &[("IMG-20260610-WA0001.jpg", Says::default())]);
    let input = s.gather(&of_2026());
    let photo = &input.photos[0];
    assert_eq!(photo.offer.taken, clock("2026-06-10T00:00:00"));
    assert_eq!(photo.from, PhotoFrom::None);
}

#[test]
fn of_several_the_nearest_in_time_has_it() {
    let s = Setup::new();
    // 10:00 to 11:00 and 11:20 to 12:00.
    let first = s.walk("2026-06-10T08:00:00Z", 60);
    let second = s.walk("2026-06-10T09:20:00Z", 40);
    let taken = [
        ("a.jpg", at("11:09:59"), None),
        ("b.jpg", at("11:10:01"), None),
        // As near to both: that of the shorter one.
        ("c.jpg", at("11:10:00"), None),
    ];
    let from = s.from(&photos(&taken));
    let [first, second] = [first, second].map(PhotoFrom::Tour);
    assert_eq!(from, [first, second, second]);
}

#[test]
fn a_flight_within_a_tour_has_its_photos() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 240);
    let flight = s.flight("2026-06-10", Some("2026-06-10T10:00:00Z"), Some(30));
    let taken = [
        ("a.jpg", at("12:10:00"), None),
        ("b.jpg", at("11:50:00"), None),
        // It has no line, so where the photo was taken says nothing.
        ("c.jpg", at("12:20:00"), Some(beside(HERE, 5000.0))),
        ("d.jpg", at("12:45:01"), Some(beside(HERE, 5000.0))),
    ];
    let from = s.from(&photos(&taken));
    let (tour, flight) = (PhotoFrom::Tour(tour), PhotoFrom::Flight(flight));
    assert_eq!(from, [flight, tour, flight, PhotoFrom::None]);
}

#[test]
fn no_photo_is_of_a_drive() {
    let s = Setup::new();
    let drive = s.ride("2026-06-10T08:00:00Z", &[(90.0, 60)]);
    let noon = at("12:00:00");
    let attached = Says {
        taken: Some(&noon),
        ..Says::default()
    };
    let attached = s.attach(drive, "attached", &attached);
    let from = s.from(&photos(&[("a.jpg", at("10:30:00"), None)]));
    assert_eq!(from, [PhotoFrom::None]);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].standing, Standing::LeftOut);
    assert_eq!(of(&input, attached).from, PhotoFrom::None);

    // Unless the user says that it is none.
    s.app.tour_is_fine(&[drive]).unwrap();
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].standing, Standing::Counts);
    assert!((input.photos.iter()).all(|photo| photo.from == PhotoFrom::Tour(drive)));
    assert_eq!(input.photos.len(), 2);
}

/// It was taken in the car, just before the walk began.
#[test]
fn a_photo_that_hangs_on_a_drive_is_not_of_the_tour_after_it() {
    let s = Setup::new();
    let drive = s.ride("2026-06-10T07:00:00Z", &[(90.0, 55)]);
    let walk = s.walk("2026-06-10T08:00:00Z", 60);
    let taken = at("09:54:00");
    let says = || Says {
        taken: Some(&taken),
        ..Says::default()
    };
    let photo = s.attach(drive, "a", &says());
    // Of one in a folder nobody knows better.
    s.folder("a", &[("b.jpg", says())]);
    let input = s.gather(&of_2026());
    assert_eq!(of(&input, photo).from, PhotoFrom::None);
    let of_folder = of(&input, s.id("a", "b.jpg"));
    assert_eq!(of_folder.from, PhotoFrom::Tour(walk));
}

#[test]
fn what_looks_like_another_sport_is_left_out_and_partly_a_drive_is_not() {
    let s = Setup::new();
    let partly = s.ride("2026-06-10T08:00:00Z", &[(25.0, 60), (90.0, 5)]);
    let points = section(utc("2026-06-12T08:00:00Z"), HERE, &[(20.0, 20), (24.0, 20)]);
    let bike = s.import(Activity::Hike, points);
    let board = s.ride("2026-06-14T08:00:00Z", &[(15.0, 20)]);
    s.app.set_longboard_since(Some("2026-06-01")).unwrap();
    let from = s.from(&photos(&[("a.jpg", at("10:30:00"), None)]));
    assert_eq!(from, [PhotoFrom::Tour(partly)]);
    let input = s.gather(&of_2026());
    let standings: Vec<_> = input.tours.iter().map(|t| (t.id, t.standing)).collect();
    assert_eq!(
        standings,
        [
            (partly, Standing::PartlyCar),
            (bike, Standing::LeftOut),
            (board, Standing::LeftOut),
        ]
    );
    s.app.tour_is_fine(&[partly, bike, board]).unwrap();
    let input = s.gather(&of_2026());
    assert!(input.tours.iter().all(|t| t.standing == Standing::Counts));
}

#[test]
fn a_photo_of_a_tour_is_of_it_whenever_it_was_taken() {
    let s = Setup::new();
    let morning = s.walk("2026-06-10T06:00:00Z", 60);
    s.walk("2026-06-10T14:00:00Z", 60);
    let evening = at("16:30:00");
    let says = Says {
        taken: Some(&evening),
        ..Says::default()
    };
    let photo = s.attach(morning, "a", &says);
    let input = s.gather(&of_2026());
    assert_eq!(of(&input, photo).from, PhotoFrom::Tour(morning));
}

/// Somebody went on with the recording two days later.
#[test]
fn a_photo_from_a_pause_of_days_is_not_of_the_tour() {
    let s = Setup::new();
    let mut points = section(utc("2026-06-08T08:00:00Z"), HERE, &[(4.0, 60)]);
    let end = points[points.len() - 1];
    let again = [end.lat, end.lon];
    points.extend(section(utc("2026-06-10T14:00:00Z"), again, &[(4.0, 60)]));
    let tour = s.import(Activity::Hike, points);
    let taken = [
        ("a.jpg", at("12:00:00"), None),
        ("b.jpg", at("16:30:00"), None),
    ];
    let from = s.from(&photos(&taken));
    assert_eq!(from, [PhotoFrom::None, PhotoFrom::Tour(tour)]);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].start, clock("2026-06-08T10:00:00"));
    assert_eq!(input.tours[0].end, clock("2026-06-10T17:00:00"));
}

/// Its photos are of the period all the same.
#[test]
fn photos_of_recordings_that_are_not_in_the_review_are_of_none() {
    let s = Setup::new();
    let mut points = section(0, HERE, &[(4.0, 10)]);
    points.iter_mut().for_each(|point| point.time_ms = None);
    let planned = s.import(Activity::Hike, points);
    let doubtful = s.igc_of("sky-no-takeoff.igc");
    let other_year = s.flight("2025-06-10", Some("2025-06-10T10:00:00Z"), Some(30));
    let tracks = [planned, doubtful, other_year];
    let time = Some(utc("2026-06-10T10:00:00Z"));
    let noon = at("12:00:00");
    let now = Says {
        taken: Some(&noon),
        ..Says::default()
    };
    for (n, track) in tracks.into_iter().enumerate() {
        s.attach_as(track, &format!("{n}"), &now, MediaSource::Library, time);
        // Of the year of that flight.
        let old = Says {
            taken: Some("2025:06:10 12:00:00"),
            ..Says::default()
        };
        let old_time = Some(utc("2025-06-10T10:00:00Z"));
        s.attach_as(
            track,
            &format!("old {n}"),
            &old,
            MediaSource::Library,
            old_time,
        );
    }
    let input = s.gather(&of_2026());
    assert_eq!(input.photos.len(), tracks.len());
    for photo in &input.photos {
        assert_eq!(photo.from, PhotoFrom::None);
        assert_eq!(photo.offer.taken, clock("2026-06-10T12:00:00"));
    }
    assert_eq!((input.tours.len(), input.flights.len()), (0, 0));
    let told = "1 Tour hat kein Datum und fehlt im Rückblick";
    assert_eq!(input.problems, [told]);
}
