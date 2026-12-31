//! Whether a journey was a stay in one town.

use super::*;
use crate::review::{Chapter, ChapterKind, OutlineDay};

/// What a journey is called whose days have so many photos at these places.
pub fn journey(days: &[&[([f64; 2], usize)]], from: PhotoFrom, places: Vec<Place>) -> String {
    let mut input = at_home();
    let mut outline = outlined(&input, ReviewKind::Mixed);
    let mut next = 1..;
    let mut made = Vec::new();
    for (day, photos_at) in (1..).zip(days) {
        let date = date(8, day);
        let places = photos_at.iter().flat_map(|(at, n)| vec![Some(*at); *n]);
        // Of one nobody knows where it was taken.
        let photos: Vec<_> = places
            .chain([None])
            .zip(&mut next)
            .map(|(place, id)| crate::review::ReviewPhoto {
                from,
                ..photo(id, at(date, 700), place)
            })
            .collect();
        made.push(OutlineDay {
            date,
            what: DayKind::Away,
            tours: Vec::new(),
            flights: Vec::new(),
            photos: photos.iter().map(|photo| photo.offer.id).collect(),
            ticked: true,
        });
        input.photos.extend(photos);
    }
    outline.chapters = vec![Chapter {
        id: Uuid::nil(),
        kind: ChapterKind::Journey,
        title: "Schlicht".into(),
        keywords: String::new(),
        ticked: true,
        own_title: false,
        days: made,
    }];
    name_places(&input, &outline, &drawn(places))
        .titles
        .remove(0)
}

fn towns() -> Vec<Place> {
    let town = |name, at| place(Town, name, at, None);
    vec![town("Beispielort", TOP), town("Dorf", other())]
}

#[test]
fn a_day_belongs_to_the_town_of_most_of_its_photos() {
    let nowhere = beside(TOP, 100_000.0);
    let of = |day: &[([f64; 2], usize)]| journey(&[day, day], PhotoFrom::None, towns());
    assert_eq!(of(&[(TOP, 3), (other(), 2)]), "In Beispielort");
    assert_eq!(of(&[(TOP, 2), (other(), 2)]), "Schlicht");
    assert_eq!(of(&[(TOP, 2), (other(), 3)]), "In Dorf");
    // Where no town is near counts as well, and at home.
    for elsewhere in [nowhere, HOME] {
        assert_eq!(of(&[(TOP, 3), (elsewhere, 2)]), "In Beispielort");
        assert_eq!(of(&[(TOP, 2), (elsewhere, 2)]), "Schlicht");
    }
}

/// Passing through on every day is no stay.
#[test]
fn a_town_of_a_few_photos_a_day_names_no_journey() {
    let day = [(TOP, 1), (other(), 1), (beside(TOP, 100_000.0), 1)];
    assert_eq!(
        journey(&[&day, &day, &day], PhotoFrom::None, towns()),
        "Schlicht"
    );
}

/// From above people see towns they are not in.
#[test]
fn photos_of_a_flight_tell_no_town() {
    let day = [(TOP, 5)];
    let of = |from| journey(&[&day, &day], from, towns());
    assert_eq!(of(PhotoFrom::None), "In Beispielort");
    assert_eq!(of(PhotoFrom::Flight(Uuid::from_u128(7))), "Schlicht");
}
