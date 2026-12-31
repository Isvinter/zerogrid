use super::*;
use crate::review::testing::*;
use crate::review::{PhotoFrom, ReviewPhoto};

/// What was found of these photos beside a month at home.
fn found(photos: Vec<ReviewPhoto>) -> Vec<(Date, DayKind, Vec<u128>)> {
    let mut input = at_home();
    input.photos.extend(photos);
    let days = outdoor_days(&input, Some(HOME)).into_iter();
    days.map(|(date, kind, photos)| (date, kind, numbers(&photos)))
        .collect()
}

fn day() -> Date {
    date(2, 10)
}

#[test]
fn three_photos_that_sound_like_it_are_a_day_outdoors() {
    let photos = |count| views(1, day(), count, "Skitour", km(50.0));
    assert!(found(photos(2)).is_empty());
    assert_eq!(found(photos(3)), [(day(), DayKind::Ski, vec![1, 2, 3])]);
    // Not on two days, and not on a recording.
    let mut two_days = photos(3);
    two_days[2].offer.taken = at(date(2, 11), 600);
    assert!(found(two_days).is_empty());
    let mut recorded = photos(3);
    recorded[0].from = PhotoFrom::Tour(Uuid::from_u128(9));
    assert!(found(recorded).is_empty());
}

#[test]
fn a_day_outdoors_is_further_than_15_km_from_home() {
    let sledge = |place| views(1, day(), 5, "Schlitten", place);
    assert!(found(sledge(HOME)).is_empty() && found(sledge(km(14.9))).is_empty());
    assert_eq!(found(sledge(km(15.1))).len(), 1);
    // Without places the words alone count.
    let mut unknown = sledge(HOME);
    for photo in &mut unknown {
        photo.place = None;
    }
    assert_eq!(found(unknown.clone()).len(), 1);
    // One that knows its place speaks for the others.
    unknown[4].place = Some(HOME);
    assert!(found(unknown.clone()).is_empty());
    unknown[4].place = Some(km(50.0));
    assert_eq!(found(unknown).len(), 1);
}

#[test]
fn photos_at_home_do_not_make_up_the_three() {
    let mut photos = views(1, day(), 4, "Schnee", km(50.0));
    photos[0].place = Some(HOME);
    assert_eq!(found(photos.clone())[0].2, [2, 3, 4]);
    photos[1].place = Some(HOME);
    assert!(found(photos).is_empty());
}

#[test]
fn what_was_taken_up_to_90_minutes_before_and_after_belongs_to_it() {
    // From 10:00 to 10:20.
    let mut photos = views(1, day(), 3, "Ski", km(50.0));
    let place = Some(km(50.0));
    for (id, minute) in [(11, 509), (12, 510), (13, 615), (14, 710), (15, 711)] {
        photos.push(photo(id, at(day(), minute), place));
    }
    photos.push(photo(16, at(day(), 610), None));
    // The party in the evening.
    photos.extend(people(21, date(2, 11), 5, km(50.0)));
    photos.push(photo(31, at(day(), 1200), None));
    let days = found(photos);
    assert_eq!(days, [(day(), DayKind::Ski, vec![1, 2, 3, 12, 13, 14, 16])]);
}

#[test]
fn what_is_up_to_25_km_away_belongs_to_it_but_nothing_at_home() {
    let mut photos = views(1, day(), 3, "Ski", km(30.0));
    for (id, north) in [(11, 54.9), (12, 55.1), (13, 15.1), (14, 14.9)] {
        photos.push(photo(id, at(day(), 610), Some(km(north))));
    }
    assert_eq!(found(photos)[0].2, [1, 2, 3, 11, 13]);
}

#[test]
fn a_photo_without_a_time_belongs_to_it_if_its_place_says_so() {
    let mut photos = views(1, day(), 3, "Ski", km(50.0));
    photos.push(photo(11, at(day(), 0), Some(km(50.0))));
    photos.push(photo(12, at(day(), 0), None));
    photos.push(photo(13, at(day(), 0), Some(km(90.0))));
    assert_eq!(found(photos)[0].2, [1, 2, 3, 11]);
    // None of the three has a time.
    let mut photos = views(1, day(), 3, "Ski", km(50.0));
    for photo in &mut photos {
        photo.offer.taken = at(day(), 0);
    }
    photos.push(photo(11, at(day(), 1200), Some(km(50.0))));
    photos.push(photo(12, at(day(), 1200), None));
    assert_eq!(found(photos)[0].2, [1, 2, 3, 11]);
}

#[test]
fn photos_of_a_folder_that_is_always_outdoors_count_as_they_are() {
    let mut photos = vec![photo(1, at(day(), 1200), Some(HOME))];
    photos[0].always_outdoor = true;
    let days = [(day(), DayKind::Outdoors, vec![1])];
    assert_eq!(found(photos.clone()), days);
    // With others that make a day of their own.
    photos.extend(views(11, day(), 3, "Ski", km(50.0)));
    assert_eq!(found(photos)[0].1, DayKind::Ski);
}

#[test]
fn a_word_that_tells_little_counts_beside_one_that_tells_more() {
    let mut photos = views(1, day(), 3, "Rucksack", km(50.0));
    assert!(found(photos.clone()).is_empty());
    photos[1].words = vec!["Gipfelkreuz".into()];
    assert_eq!(found(photos), [(day(), DayKind::Mountains, vec![1, 2, 3])]);
}

#[test]
fn a_city_is_no_day_outdoors() {
    assert!(found(views(1, day(), 30, "Kirche", km(300.0))).is_empty());
}

#[test]
fn of_several_kinds_skiing_wins() {
    let mut photos = views(1, day(), 5, "Berg", km(50.0));
    photos[3].words = vec!["Klettersteig".into()];
    assert_eq!(found(photos.clone())[0].1, DayKind::Climbing);
    photos[4].words = vec!["Skitour".into()];
    assert_eq!(found(photos)[0].1, DayKind::Ski);
    let snow = views(1, day(), 5, "Schnee", km(50.0));
    assert_eq!(found(snow)[0].1, DayKind::Outdoors);
}

#[test]
fn a_lift_in_the_snow_is_skiing_and_in_summer_it_is_not() {
    let mut photos = views(1, day(), 4, "Piste", km(50.0));
    assert!(found(photos.clone()).is_empty());
    photos[0].words = vec!["Berg".into()];
    assert_eq!(found(photos.clone())[0].1, DayKind::Mountains);
    photos[0].words.push("Neuschnee".into());
    assert_eq!(found(photos.clone())[0].1, DayKind::Ski);
    photos[0].words = vec!["Skihelm".into()];
    assert_eq!(found(photos.clone())[0].1, DayKind::Ski);
    assert!(found(views(1, day(), 5, "Skihelm", km(50.0))).is_empty());
    // Not by snow at home.
    photos[0].words = vec!["Berg".into()];
    photos.push(photo(11, at(day(), 1200), Some(HOME)));
    photos[4].words = vec!["Schnee".into()];
    assert_eq!(found(photos)[0].1, DayKind::Mountains);
}

#[test]
fn screenshots_of_a_tour_make_no_day_outdoors() {
    let shots = |word: &str| {
        let mut photos = views(1, day(), 7, "Fahrradtour", km(50.0));
        for photo in &mut photos {
            photo.words.push(word.into());
        }
        photos
    };
    assert_eq!(found(shots("Sonne"))[0].1, DayKind::Bike);
    assert!(found(shots("Höhenprofil")).is_empty());
    let mut marked = shots("Screenshot");
    for photo in &mut marked {
        photo.always_outdoor = true;
    }
    assert!(found(marked).is_empty());
}
