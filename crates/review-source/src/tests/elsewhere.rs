//! Photos that somebody put on a recording they were not taken on.

use super::*;

fn says(taken: &str, place: Option<[f64; 2]>) -> Says<'_> {
    Says {
        taken: Some(taken),
        place,
        ..Says::default()
    }
}

#[test]
fn a_photo_of_another_day_stands_on_its_own() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let there = Some(beside(HERE, 25_000.0));
    let old = s.attach(tour, "a", &says("2026:02:03 12:00:00", there));
    s.attach(tour, "b", &says("2025:02:03 12:00:00", there));
    let input = s.gather(&of_2026());
    // That of 2025 is not in the period.
    assert_eq!(ids(&input), [old]);
    let photo = of(&input, old);
    assert_eq!(photo.from, PhotoFrom::None);
    assert_eq!(photo.offer.taken, clock("2026-02-03T12:00:00"));
    // It was there on that day.
    assert!(photo.place.is_some());
}

/// The tour is from 10 to 11 o'clock, the flight from 12 to 12:30.
#[test]
fn a_photo_fits_12_hours_around_its_recording() {
    let times = [
        ("2026:06:09 21:59:59", false, false),
        ("2026:06:09 22:00:00", true, false),
        ("2026:06:10 00:00:00", true, true),
        ("2026:06:10 23:00:00", true, true),
        ("2026:06:10 23:00:01", false, true),
        ("2026:06:11 00:30:00", false, true),
        ("2026:06:11 00:30:01", false, false),
    ];
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let flight = s.flight("2026-06-10", Some("2026-06-10T10:00:00Z"), Some(30));
    let added = times.map(|(taken, of_tour, of_flight)| {
        let on = |track, name: &str| s.attach(track, &format!("{name}{taken}"), &says(taken, None));
        [
            (on(tour, "a"), of_tour, PhotoFrom::Tour(tour)),
            (on(flight, "b"), of_flight, PhotoFrom::Flight(flight)),
        ]
    });
    let input = s.gather(&of_2026());
    for (id, fits, from) in added.into_iter().flatten() {
        let photo = of(&input, id);
        let expected = if fits { from } else { PhotoFrom::None };
        assert_eq!(photo.from, expected, "{:?}", photo.offer.taken);
    }
}

/// From the first to the last day of the tour, also in a pause of days.
#[test]
fn a_photo_of_a_tour_of_days_fits_on_each() {
    let s = Setup::new();
    let mut points = section(utc("2026-06-08T08:00:00Z"), HERE, &[(4.0, 60)]);
    let end = points[points.len() - 1];
    let again = [end.lat, end.lon];
    points.extend(section(utc("2026-06-12T14:00:00Z"), again, &[(4.0, 60)]));
    let tour = s.import(Activity::Hike, points);
    let photo = s.attach(tour, "a", &says("2026:06:10 12:00:00", None));
    assert_eq!(of(&s.gather(&of_2026()), photo).from, PhotoFrom::Tour(tour));
}

/// Only the name of its copy in a folder says the day.
#[test]
fn a_photo_without_a_clock_fits_on_the_days_next_to_its_recording() {
    let names = [
        ("IMG-20260608-WA0001.jpg", false),
        ("IMG-20260609-WA0001.jpg", true),
        ("IMG-20260611-WA0001.jpg", true),
        ("IMG-20260612-WA0001.jpg", false),
    ];
    for flies in [false, true] {
        let s = Setup::new();
        let (track, from) = if flies {
            let flight = s.flight("2026-06-10", None, None);
            (flight, PhotoFrom::Flight(flight))
        } else {
            let tour = s.walk("2026-06-10T08:00:00Z", 60);
            (tour, PhotoFrom::Tour(tour))
        };
        s.folder("a", &names.map(|(name, _)| (name, Says::default())));
        let attached = names.map(|(name, _)| s.attach(track, name, &Says::default()));
        let input = s.gather(&of_2026());
        for (id, (name, fits)) in attached.into_iter().zip(names) {
            let photo = of(&input, id);
            let expected = if fits { from } else { PhotoFrom::None };
            assert_eq!(photo.from, expected, "{name}");
            let day = photo.offer.taken.date().to_string().replace('-', "");
            assert!(name.contains(&day), "{name}");
        }
    }
}

#[test]
fn a_flight_of_which_only_the_day_is_known_fits_12_hours_around_that() {
    let times = [
        ("2026:06:09 11:59:59", false),
        ("2026:06:09 12:00:00", true),
        ("2026:06:11 12:00:00", true),
        ("2026:06:11 12:00:01", false),
    ];
    let s = Setup::new();
    let flight = s.flight("2026-06-10", None, None);
    let added = times.map(|(taken, fits)| (s.attach(flight, taken, &says(taken, None)), fits));
    let input = s.gather(&of_2026());
    for (id, fits) in added {
        let photo = of(&input, id);
        let is_of_it = photo.from == PhotoFrom::Flight(flight);
        assert_eq!(is_of_it, fits, "{:?}", photo.offer.taken);
    }
}

#[test]
fn a_place_far_from_the_line_is_not_that_of_the_photo() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    // It has no line.
    let flight = s.flight("2026-06-10", Some("2026-06-10T10:00:00Z"), Some(30));
    let added = [
        (tour, 19_900.0, true),
        (tour, 20_100.0, false),
        (flight, 90_000.0, true),
    ]
    .map(|(track, metres, stays)| {
        let says = says("2026:06:10 10:30:00", Some(beside(HERE, metres)));
        (track, s.attach(track, &format!("{metres}"), &says), stays)
    });
    let input = s.gather(&of_2026());
    for (track, id, stays) in added {
        let photo = of(&input, id);
        let (PhotoFrom::Tour(on) | PhotoFrom::Flight(on)) = photo.from else {
            panic!("{stays}");
        };
        assert_eq!((on, photo.place.is_some()), (track, stays));
    }
}

/// The wrong one first, and the other way round.
#[test]
fn of_two_recordings_with_a_photo_that_which_fits_has_it() {
    let s = Setup::new();
    let june = s.walk("2026-06-10T08:00:00Z", 60);
    let may = s.walk("2026-05-10T08:00:00Z", 60);
    for (taken, tour) in [("2026:06:10 10:30:00", june), ("2026:05:10 10:30:00", may)] {
        let both = [june, may].map(|on| s.attach(on, taken, &says(taken, None)));
        let input = s.gather(&of_2026());
        assert_eq!(of(&input, sorted(both)[0]).from, PhotoFrom::Tour(tour));
    }
}

/// But one on a tour that is not in the review is of none: that may be the right one.
#[test]
fn a_photo_on_a_wrong_recording_is_of_that_which_ran_meanwhile() {
    let s = Setup::new();
    let june = s.walk("2026-06-10T08:00:00Z", 60);
    let may = s.walk("2026-05-10T08:00:00Z", 60);
    let other_year = s.walk("2025-06-10T08:00:00Z", 60);
    let taken = "2026:05:10 10:30:00";
    // Where the tour was half an hour after its begin.
    let near = Some(beside([HERE[0] + 2_000.0 / M_PER_DEG, HERE[1]], 100.0));
    let far = Some(beside(HERE, 25_000.0));
    let meanwhile = s.attach(june, "a", &says(taken, near));
    let elsewhere = s.attach(june, "b", &says(taken, far));
    let later = s.attach(june, "c", &says("2026:05:10 15:00:00", near));
    let time = Some(utc("2026-05-10T08:30:00Z"));
    let not_in_it = s.attach_as(
        other_year,
        "d",
        &says(taken, near),
        MediaSource::Library,
        time,
    );
    let input = s.gather(&of_2026());
    let from = [meanwhile, elsewhere, later, not_in_it].map(|id| of(&input, id).from);
    let none = PhotoFrom::None;
    assert_eq!(from, [PhotoFrom::Tour(may), none, none, none]);
}
