//! Nobody learns from a book where its owner lives.

use super::*;
use crate::review::taken;

/// A hike whose top is so many kilometres from home, with everything there.
fn near_home(north: f64) -> Named {
    let top = km(north);
    let mut input = one_hike(top, 2100.0);
    // Many more begin at home.
    for id in 10..40 {
        input
            .tours
            .push(tour(id, Activity::Bike, date(9, 1), [HOME; 2]));
    }
    let map = vec![
        peak("Hausberg", top, 2104),
        place(Pass, "Hausjoch", top, Some(2100)),
        place(Hut, "Haushütte", top, None),
        place(Town, "Hausen", top, None),
    ];
    named(&input, map)
}

#[test]
fn nothing_near_home_is_told_anywhere() {
    for north in [10.0, 14.9] {
        let named = near_home(north);
        assert!(named.strip.is_empty());
        assert!(named.days.iter().all(|(_, places)| places.is_empty()));
        assert!(named.titles.iter().all(|title| !title.contains("Haus")));
    }
    let named = near_home(15.1);
    assert_eq!(strip(&named, 100), Some("Hausberg, 2.104 m"));
    assert!(named.titles.contains(&"Hausberg".to_owned()));
}

/// The nearest one is not told; the next would be wrong. Nor is anything told of a photo
/// that was taken near home.
#[test]
fn no_other_name_stands_for_one_near_home() {
    let strips = |taken: f64, towns: &[(&str, f64)]| {
        let mut input = one_hike(km(taken), 2100.0);
        input.photos.extend((0..40).map(|i| {
            let day = date(1 + (i / 28) as u8, 1 + (i % 28) as u8);
            photo(500 + i as u128, at(day, 700), Some(HOME))
        }));
        let towns = towns
            .iter()
            .map(|(name, at)| place(Town, name, km(*at), None));
        named(&input, towns.collect()).strip.len()
    };
    assert_eq!(strips(16.0, &[("Nah", 14.5), ("Fern", 19.0)]), 0);
    assert_eq!(strips(16.0, &[("Nah", 12.5), ("Fern", 19.0)]), 12);
    assert_eq!(strips(14.0, &[("Fern", 16.0)]), 0);
}

/// A journey is called after the town its photos are nearest to, but not if that is near
/// home.
#[test]
fn a_journey_is_not_called_after_a_town_near_home() {
    let of = |north: f64| {
        let day = [(km(north + 1.0), 6)];
        let town = place(Town, "Beispielort", km(north), None);
        stays::journey(&[&day, &day, &day], PhotoFrom::None, vec![town])
    };
    assert_eq!(of(15.1), "In Beispielort");
    assert_eq!(of(14.9), "Schlicht");
}

/// A model could repeat them from a note.
#[test]
fn the_settlements_near_home_are_known_so_that_no_text_says_them() {
    let mut input = at_home();
    add_tour(&mut input, hike(1, date(5, 3), km(100.0), 2100.0), 12);
    let map = vec![
        place(Town, "Heimdorf", km(1.0), None),
        place(Town, "Nebendorf", km(14.0), None),
        place(Town, "Heimdorf", km(3.0), None),
        place(Town, "Ferndorf", km(16.0), None),
        place(Hut, "Haushütte", km(2.0), None),
    ];
    assert_eq!(
        named(&input, map.clone()).near_home,
        ["Heimdorf", "Nebendorf"]
    );
    let outline = outlined(&input, ReviewKind::Outdoor);
    // Also alone, and of what a run makes the book from.
    for input in [&input, &taken(&input, &outline)] {
        let alone = names_near_home(input, &drawn(map.clone()));
        assert_eq!(alone, ["Heimdorf", "Nebendorf"]);
    }
    assert!(
        name_places(&input, &outline, &NoGround)
            .near_home
            .is_empty()
    );
}
