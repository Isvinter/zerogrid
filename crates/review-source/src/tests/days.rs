//! Which day and which year something is of.

use super::*;

fn says(taken: &str) -> Says<'_> {
    Says {
        taken: Some(taken),
        ..Says::default()
    }
}

#[test]
fn a_tour_has_its_times_its_line_and_its_values() {
    let s = Setup::new();
    let id = s.walk("2026-06-10T08:00:00Z", 60);
    let input = s.gather(&of_2026());
    let tour = &input.tours[0];
    assert_eq!((tour.id, tour.activity), (id, Activity::Hike));
    assert_eq!(tour.start, clock("2026-06-10T10:00:00"));
    assert_eq!(tour.end, clock("2026-06-10T11:00:00"));
    assert_eq!(tour.values, s.app.tour_inputs().unwrap()[0]);
    assert_eq!(tour.line.len(), 361);
    let first = tour.line[0];
    assert_eq!((first.at, first.ele), (HERE, Some(500.0)));
    assert_eq!(first.time, Some(tour.start));
    assert_eq!(tour.line[360].time, Some(tour.end));
    assert!(input.problems.is_empty(), "{:?}", input.problems);
}

#[test]
fn a_long_line_has_2000_points() {
    let s = Setup::new();
    let mut points = section(utc("2026-06-10T04:00:00Z"), HERE, &[(4.0, 600)]);
    points[1801].ele = Some(1234.0);
    let last = points[3600].lat;
    s.import(Activity::Hike, points);
    let line = &s.gather(&of_2026()).tours[0].line;
    assert!((1900..=2000).contains(&line.len()), "{}", line.len());
    assert_eq!(line[0].at, HERE);
    // GPX has seven digits.
    assert!((line[line.len() - 1].at[0] - last).abs() < 1e-6);
    assert!(line.iter().any(|point| point.ele == Some(1234.0)));
}

#[test]
fn a_tour_over_midnight_is_one_with_its_photos_of_both_days() {
    let s = Setup::new();
    // 23 o'clock to 1 o'clock.
    let tour = s.walk("2026-06-10T21:00:00Z", 120);
    let photos = [
        ("a.jpg", says("2026:06:10 23:30:00")),
        ("b.jpg", says("2026:06:11 00:30:00")),
    ];
    assert_eq!(s.from(&photos), [PhotoFrom::Tour(tour); 2]);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours.len(), 1);
    assert_eq!(input.tours[0].start.date(), date("2026-06-10"));
    assert_eq!(input.tours[0].end.date(), date("2026-06-11"));
    let days: Vec<_> = input.photos.iter().map(|p| p.offer.taken.date()).collect();
    assert_eq!(days, [date("2026-06-10"), date("2026-06-11")]);
}

#[test]
fn a_tour_over_new_year_is_of_the_year_it_begins_in() {
    let s = Setup::new();
    // From 23 o'clock on the clocks here, though both ends are of 2025 in UTC.
    let tour = s.walk("2025-12-31T21:00:00Z", 118);
    let old = s.attach(tour, "old", &says("2025:12:31 23:30:00"));
    let new = s.attach(tour, "new", &says("2026:01:01 00:30:00"));
    s.folder("a", &[("a.jpg", says("2026:01:01 00:40:00"))]);
    let of_folder = s.id("a", "a.jpg");

    let before = s.gather(&from_to("2025-01-01", "2025-12-31"));
    assert_eq!(before.tours.len(), 1);
    assert_eq!(before.tours[0].values, s.app.tour_inputs().unwrap()[0]);
    assert_eq!(ids(&before), [old]);
    assert_eq!(before.photos[0].from, PhotoFrom::Tour(tour));

    // Its photos of the new year are not lost, but it is not there.
    let after = s.gather(&of_2026());
    assert!(after.tours.is_empty());
    assert_eq!(ids(&after), sorted([new, of_folder]));
    assert!(after.photos.iter().all(|p| p.from == PhotoFrom::None));
}

#[test]
fn a_period_has_its_first_and_its_last_day() {
    let s = Setup::new();
    s.walk("2026-06-09T21:59:50Z", 10);
    let first = s.walk("2026-06-09T22:00:00Z", 10);
    let last = s.walk("2026-06-11T21:59:50Z", 10);
    s.walk("2026-06-11T22:00:00Z", 10);
    let photos = [
        ("a.jpg", says("2026:06:09 23:59:59")),
        ("b.jpg", says("2026:06:10 00:00:01")),
        ("c.jpg", says("2026:06:11 23:59:59")),
        ("d.jpg", says("2026:06:12 00:00:00")),
    ];
    s.folder("a", &photos);
    let input = s.gather(&from_to("2026-06-10", "2026-06-11"));
    let tours: Vec<Uuid> = input.tours.iter().map(|tour| tour.id).collect();
    assert_eq!(tours, [first, last]);
    let inside = ["b.jpg", "c.jpg"].map(|file| s.id("a", file));
    let found: Vec<Uuid> = input.photos.iter().map(|photo| photo.offer.id).collect();
    assert_eq!(found, inside);
}

/// Far to the east it is already the next day.
#[test]
fn a_tour_abroad_has_the_clock_of_its_photos() {
    let s = Setup::new();
    let there = [28.0, 85.0];
    let tour = s.walk_from(there, "2026-06-10T20:00:00Z", 120);
    let attached = Says {
        offset: Some("+05:45"),
        ..says("2026:06:11 02:00:00")
    };
    let attached = s.attach(tour, "a", &attached);
    // This one does not say its offset, nor where it was.
    s.folder("a", &[("b.jpg", says("2026:06:11 03:50:00"))]);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].start, clock("2026-06-11T01:45:00"));
    assert_eq!(input.tours[0].line[0].time, Some(input.tours[0].start));
    assert_eq!(
        of(&input, attached).offer.taken,
        clock("2026-06-11T02:00:00")
    );
    let of_folder = of(&input, s.id("a", "b.jpg"));
    assert_eq!(of_folder.from, PhotoFrom::Tour(tour));

    // On its own day it is in a period, on that of the computer it is not.
    let day = |day| s.gather(&from_to(day, day)).tours.len();
    assert_eq!((day("2026-06-10"), day("2026-06-11")), (0, 1));
}

#[test]
fn photos_of_a_folder_near_its_line_say_the_clock_too() {
    let s = Setup::new();
    let there = [28.0, 85.0];
    let tour = s.walk_from(there, "2026-06-10T04:00:00Z", 120);
    let near = |taken, offset, place| Says {
        offset,
        place: Some(place),
        ..says(taken)
    };
    let photos = [
        // From home, at a time that would fit.
        ("a.jpg", near("2026:06:10 06:30:00", Some("+02:00"), HERE)),
        // From another visit on that day.
        ("b.jpg", near("2026:06:10 18:00:00", Some("+05:45"), there)),
        ("c.jpg", near("2026:06:10 10:00:00", None, there)),
        ("d.jpg", near("2026:06:10 09:50:00", Some("+05:45"), there)),
    ];
    let from = s.from(&photos);
    let (tour, none) = (PhotoFrom::Tour(tour), PhotoFrom::None);
    assert_eq!(from, [none, none, tour, tour]);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].start, clock("2026-06-10T09:45:00"));
}

/// Somebody added one of another day, or the clock of a camera was set wrongly.
#[test]
fn an_own_photo_that_does_not_fit_says_nothing_of_the_clock() {
    for taken in ["2026:06:05 12:00:00", "2026:06:10 18:00:00"] {
        let s = Setup::new();
        let there = [28.0, 85.0];
        let tour = s.walk_from(there, "2026-06-10T04:00:00Z", 120);
        let wrong = Says {
            offset: Some("+02:00"),
            ..says(taken)
        };
        s.attach(tour, "a", &wrong);
        let near = Says {
            offset: Some("+05:45"),
            place: Some(there),
            ..says("2026:06:10 10:15:00")
        };
        s.folder("a", &[("b.jpg", near)]);
        let input = s.gather(&of_2026());
        let start = input.tours[0].start;
        assert_eq!(start, clock("2026-06-10T09:45:00"), "{taken}");
    }
}

#[test]
fn a_photo_of_a_tour_without_a_time_has_the_day_of_the_tour() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let silent = s.attach(tour, "a", &Says::default());
    // Trail stores the time itself.
    let source = MediaSource::Camera;
    let time = Some(utc("2026-06-10T08:20:00Z"));
    let camera = s.attach_as(tour, "b", &Says::default(), source, time);
    let input = s.gather(&of_2026());
    let taken = |id| of(&input, id).offer.taken;
    assert_eq!(taken(silent), clock("2026-06-10T00:00:00"));
    assert_eq!(taken(camera), clock("2026-06-10T10:20:00"));
    assert!((input.photos.iter()).all(|p| p.from == PhotoFrom::Tour(tour)));
    assert!(input.problems.is_empty(), "{:?}", input.problems);
}

/// A clock was off for one point.
#[test]
fn one_wrong_time_does_not_make_a_tour_years_long() {
    let s = Setup::new();
    let mut points = section(utc("2026-06-10T08:00:00Z"), HERE, &[(4.0, 60)]);
    points[100].time_ms = Some(utc("2036-06-10T08:00:00Z"));
    points[0].time_ms = Some(utc("2006-06-10T08:00:00Z"));
    s.import(Activity::Hike, points);
    // The clocks here were not always two hours ahead.
    let zone = |ms| {
        if ms < utc("2020-01-01T00:00:00Z") {
            60
        } else {
            120
        }
    };
    let input = gather(&s.app, &s.library, &of_2026(), &zone).unwrap();
    let tour = &input.tours[0];
    assert_eq!(tour.start, clock("2026-06-10T10:00:10"));
    assert_eq!(tour.end, clock("2026-06-10T11:00:00"));
    assert_eq!((tour.line[0].time, tour.line[100].time), (None, None));
    assert!(tour.line[1].time.is_some());
}

#[test]
fn a_flight_has_the_times_of_its_recording_or_only_its_day() {
    let s = Setup::new();
    let recorded = s.igc();
    let detail = s.app.track_detail(recorded).unwrap().flight.unwrap().entry;
    let by_hand = s.flight("2026-06-10", None, Some(20));
    let timed = s.flight("2026-06-11", Some("2026-06-11T10:00:00Z"), Some(20));
    // Entered with a time that is of another day here.
    let odd = s.flight("2026-06-12", Some("2026-06-12T23:00:00Z"), Some(20));
    s.flight("2025-06-10", None, Some(20));

    let input = s.gather(&of_2026());
    let flights: Vec<_> = (input.flights.iter())
        .map(|f| (f.values.id, f.start, f.end))
        .collect();
    let midnight = |day: &str| clock(&format!("{day}T00:00:00"));
    let takeoff = LocalTime::from_utc(detail.start_ms.unwrap(), 120);
    let landing = LocalTime(takeoff.0 + i64::from(detail.duration_s.unwrap()) * 1000);
    let noon = clock("2026-06-11T12:00:00");
    assert_eq!(
        flights,
        [
            (by_hand, midnight("2026-06-10"), midnight("2026-06-10")),
            (timed, noon, LocalTime(noon.0 + 20 * MINUTE)),
            (odd, midnight("2026-06-12"), midnight("2026-06-12")),
            (recorded, takeoff, landing),
        ]
    );
    assert!(input.flights[0].line.is_empty());
    let line = &input.flights[3].line;
    assert!(!line.is_empty() && (line[0].at[0] - 45.5).abs() < 0.1);
    assert_eq!(input.flights[3].values.max_altitude_m, {
        let values = s.app.flight_inputs().unwrap();
        values
            .iter()
            .find(|f| f.id == recorded)
            .unwrap()
            .max_altitude_m
    });
}

#[test]
fn a_flight_has_its_photos() {
    let s = Setup::new();
    let flight = s.flight("2026-06-10", None, None);
    let photo = s.attach(flight, "a", &says("2026:06:10 13:00:00"));
    let silent = s.attach(flight, "b", &Says::default());
    s.folder("a", &[("c.jpg", says("2026:06:10 00:05:00"))]);
    let input = s.gather(&of_2026());
    assert_eq!(of(&input, photo).from, PhotoFrom::Flight(flight));
    assert_eq!(of(&input, photo).offer.taken, clock("2026-06-10T13:00:00"));
    assert_eq!(of(&input, silent).from, PhotoFrom::Flight(flight));
    // The flight has no time, not one at midnight.
    assert_eq!(of(&input, s.id("a", "c.jpg")).from, PhotoFrom::None);
}

#[test]
fn notes_come_in_the_order_of_time() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    s.note(tour, " Zweite Notiz.\n", utc("2026-06-10T08:40:00Z"));
    s.note(tour, "Erste Notiz.", utc("2026-06-10T08:10:00Z"));
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].notes, ["Erste Notiz.", "Zweite Notiz."]);
}
