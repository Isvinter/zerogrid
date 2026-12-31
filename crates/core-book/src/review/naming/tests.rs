use core_track::Activity::*;

use super::*;
use crate::review::testing::*;
use crate::review::{ReviewInput, ReviewKind, ReviewTour};

fn day(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

#[test]
fn time_is_told_in_months_and_seasons() {
    for (first, last, told) in [
        ((5, 1), (5, 31), "im Mai"),
        ((3, 31), (4, 1), "im März und April"),
        ((6, 1), (7, 31), "im Juni und Juli"),
        ((6, 1), (8, 1), "im Sommer"),
        ((3, 1), (5, 1), "im Frühling"),
        ((9, 1), (11, 1), "im Herbst"),
        ((5, 1), (7, 1), "von Mai bis Juli"),
        ((6, 1), (9, 1), "von Juni bis September"),
        ((2, 1), (12, 1), "von Februar bis Dezember"),
        ((1, 1), (12, 1), "durchs Jahr"),
    ] {
        let (first, last) = (date(first.0, first.1), date(last.0, last.1));
        assert_eq!(season(first, last), told);
    }
    assert_eq!(
        season(day(2030, 12, 31), day(2031, 1, 1)),
        "im Dezember und Januar"
    );
    assert_eq!(season(day(2030, 12, 1), day(2031, 2, 1)), "im Winter");
}

#[test]
fn days_from_and_to() {
    for (first, last, told) in [
        (day(2030, 8, 3), day(2030, 8, 3), "3. August"),
        (day(2030, 8, 3), day(2030, 8, 8), "3. – 8. August"),
        (day(2030, 7, 30), day(2030, 8, 2), "30. Juli – 2. August"),
        (
            day(2030, 12, 30),
            day(2031, 1, 2),
            "30. Dezember 2030 – 2. Januar 2031",
        ),
        (
            day(2030, 8, 3),
            day(2031, 8, 8),
            "3. August 2030 – 8. August 2031",
        ),
    ] {
        assert_eq!(span(first, last), told);
    }
}

fn named(tours: Vec<ReviewTour>) -> String {
    let mut input = at_home();
    for tour in tours {
        add_tour(&mut input, tour, 2);
    }
    let outline = outlined(&input, ReviewKind::Outdoor);
    titles_of(&outline).join(", ")
}

#[test]
fn a_group_is_named_by_what_was_done() {
    for (activity, title) in [
        (Bike, "Mit dem Rad im August"),
        (Longboard, "Mit dem Longboard im August"),
        (SkiTour, "Skitouren im August"),
        (Hike, "Zu Fuß im August"),
        (Other, "Draußen im August"),
    ] {
        let days = [3, 10, 17].into_iter();
        let tours = days.map(|day| tour(day.into(), activity, date(8, day), [HOME, HOME]));
        assert_eq!(named(tours.collect()), title);
    }
}

/// A group of a day of each word, away from home and not on days in a row.
fn guessed(words: &[&str]) -> ReviewInput {
    let mut input = at_home();
    for (i, word) in (0..).zip(words) {
        let day = date(6 + i / 3, 1 + i % 3 * 10);
        let id = 100 * u128::from(i);
        input.photos.extend(views(id, day, 3, word, km(50.0)));
    }
    input
}

#[test]
fn what_is_only_guessed_is_not_told_as_more() {
    for (word, title) in [
        ("Skitour", "Auf Ski im Juni"),
        ("Berg", "In den Bergen im Juni"),
        ("Klettern", "Klettern und Hochtouren im Juni"),
        ("Fahrrad", "Mit dem Rad im Juni"),
        ("Zelt", "Draußen im Juni"),
    ] {
        let outline = outlined(&guessed(&[word; 3]), ReviewKind::Outdoor);
        assert_eq!(titles_of(&outline), [title]);
    }
    let outline = outlined(&guessed(&["Berg"; 9]), ReviewKind::Outdoor);
    assert_eq!(titles_of(&outline), ["In den Bergen im Sommer"]);
}

#[test]
fn a_hike_is_in_the_mountains_if_it_goes_up_enough() {
    let hikes = |ascents: [f64; 3]| {
        let hike = |(day, ascent_m)| {
            let mut hike = tour(day, Hike, date(8, day as u8), [HOME, HOME]);
            hike.values.sections = vec![climbing(ascent_m)];
            hike
        };
        named([3, 10, 17].into_iter().zip(ascents).map(hike).collect())
    };
    assert_eq!(hikes([500.0, 500.0, 0.0]), "In den Bergen im August");
    assert_eq!(hikes([500.0, 499.0, 0.0]), "Zu Fuß im August");
}

fn climbing(ascent_m: f64) -> core_track::SectionValues {
    core_track::SectionValues {
        activity: Hike,
        rest: false,
        start_ms: None,
        distance_m: 1000.0,
        ascent_m,
        descent_m: 0.0,
        dem_ascent_m: None,
        dem_descent_m: None,
        total_time_s: 60.0,
        moving_time_s: 60.0,
        max_speed_mps: 1.0,
        max_ele_m: None,
        energy: None,
        dem_energy: None,
    }
}

#[test]
fn a_journey_of_many_kinds_has_no_kind_in_its_name() {
    let on = |id, activity| tour(id, activity, date(5, id as u8), [km(200.0); 2]);
    assert_eq!(named(vec![on(3, Bike), on(4, Hike)]), "Unterwegs im Mai");
    let mostly = vec![on(3, Bike), on(4, Hike), on(5, Hike)];
    assert_eq!(named(mostly), "Zu Fuß im Mai");
}

#[test]
fn a_mix_of_what_is_done_in_the_mountains_is_told_so() {
    let named = |words: [&str; 3], city: bool| {
        let mut input = at_home();
        for (day, word) in (1..).zip(words) {
            let id = 100 * u128::from(day);
            input
                .photos
                .extend(views(id, date(2, day), 3, word, km(200.0)));
        }
        if city {
            let city = people(5000, date(2, 4), 3, km(200.0));
            input.photos.extend(city);
        }
        let outline = outlined(&input, ReviewKind::Mixed);
        titles_of(&outline).join(", ")
    };
    let mixed = ["Skitour", "Berg", "Klettersteig"];
    assert_eq!(named(mixed, false), "In den Bergen im Februar");
    assert_eq!(named(mixed, true), "In den Bergen im Februar");
    let mixed = ["Skitour", "Berg", "Fahrrad"];
    assert_eq!(named(mixed, true), "Unterwegs im Februar");
    // A walk on flat ground is nothing of the mountains.
    let mixed = |ascent_m| {
        let mut input = at_home();
        let mut hike = tour(1, Hike, date(2, 1), [km(200.0); 2]);
        hike.values.sections = vec![climbing(ascent_m)];
        add_tour(&mut input, hike, 3);
        let skis = views(200, date(2, 2), 3, "Skitour", km(200.0));
        input.photos.extend(skis);
        titles_of(&outlined(&input, ReviewKind::Outdoor)).join(", ")
    };
    assert_eq!(mixed(500.0), "In den Bergen im Februar");
    assert_eq!(mixed(499.0), "Unterwegs im Februar");
    let skis = ["Skitour", "Skitour", "Berg"];
    assert_eq!(named(skis, false), "Auf Ski im Februar");
}

#[test]
fn no_two_chapters_have_the_same_title() {
    let mut tours = Vec::new();
    for day in [3, 4, 13, 14] {
        tours.push(tour(day.into(), Bike, date(8, day), [km(200.0); 2]));
    }
    for day in [1, 20, 30] {
        tours.push(tour(day.into(), Bike, date(8, day), [HOME, HOME]));
    }
    let expected = "Mit dem Rad, 1. – 30. August, Mit dem Rad, 3. – 4. August, \
        Mit dem Rad, 13. – 14. August";
    assert_eq!(named(tours), expected);
}

#[test]
fn equal_days_are_counted() {
    let mut titles = vec![
        "Auf Ski".to_owned(),
        "Mai".into(),
        "Auf Ski".into(),
        "Auf Ski".into(),
    ];
    number(&mut titles);
    assert_eq!(titles, ["Auf Ski", "Mai", "Auf Ski (2)", "Auf Ski (3)"]);
}
