use super::*;
use crate::review::testing::*;
use crate::review::{PhotoFrom, ReviewPhoto};

/// What was found of these photos beside a month at home.
fn found(photos: Vec<ReviewPhoto>) -> Vec<(Date, DayKind, Vec<u128>)> {
    let mut input = at_home();
    input.photos.extend(photos);
    let days = outdoor_days(input.photos.iter(), Some(HOME)).into_iter();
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

/// Photos of a day with these words each, all at one place.
fn seen(photos: &[&str]) -> Vec<ReviewPhoto> {
    let mut views = views(1, day(), photos.len() as u128, "", km(300.0));
    for (photo, words) in views.iter_mut().zip(photos) {
        photo.words = words.split(", ").map(str::to_owned).collect();
    }
    views
}

fn kind_of(photos: &[&str]) -> Option<DayKind> {
    found(seen(photos)).first().map(|day| day.1)
}

#[test]
fn hills_behind_a_city_are_no_day_in_the_mountains() {
    let city = [
        "Altstadt, Berge",
        "Kuppel, Himmel, Berg",
        "Kathedrale, Platz",
        "Gasse, Berge",
        "Kaffee",
        "Brücke, Berg",
    ];
    assert_eq!(kind_of(&city), None);
    let village = ["Dorf am Meer, Berg", "Dorf, Meer, Berg", "Haus, Berge"];
    assert_eq!(kind_of(&village), None);
}

#[test]
fn a_harbour_below_mountains_is_no_day_in_them() {
    let harbour = [
        "Hafen, Boot, Berge",
        "Hafenstadt, Berg",
        "Fischerboote, Berge",
        "Eis, Berg",
    ];
    assert_eq!(kind_of(&harbour), None);
}

#[test]
fn a_walk_along_the_coast_is_a_day_outdoors() {
    let coast = [
        "Küste, Meer, Berg",
        "Wanderweg, Steilküste, Berg",
        "Meer, Rucksack, Berge",
        "Bucht, Weg, Küste, Berg",
        "Strand",
        "Meer",
    ];
    assert_eq!(kind_of(&coast), Some(DayKind::Outdoors));
    // A way alone is in every town, and a third of the photos has to show the walk.
    let little = coast.map(|words| words.replace("Weg, Küste, Berg", "Weg"));
    let little: Vec<&str> = little.iter().map(String::as_str).collect();
    assert_eq!(kind_of(&little), Some(DayKind::Outdoors));
    let less = [&little[..], &["Meer"]].concat();
    assert_eq!(kind_of(&less), None);
}

#[test]
fn a_day_in_the_mountains_may_have_a_lake_and_a_village() {
    let lake = [
        "Berg, Gipfel",
        "Gipfelkreuz",
        "Bergsee, Boot",
        "Boot, Berge",
        "Dorf, Berge",
        "Berghütte",
    ];
    assert_eq!(kind_of(&lake), Some(DayKind::Mountains));
    let villages = ["Dorf, Berg", "Bergdorf, Alpen", "Dorf, Kirche, Berg"];
    assert_eq!(kind_of(&villages), Some(DayKind::Mountains));
    // Half of them is too much.
    assert_eq!(
        kind_of(&["Berg", "Gipfel", "Hafen", "Berg"]),
        Some(DayKind::Mountains)
    );
    assert_eq!(kind_of(&["Berg", "Gipfel", "Hafen, Berg", "Strand"]), None);
}

#[test]
fn a_boat_is_of_the_sea_only_if_the_sea_is_there() {
    let lake = [
        "Bergsee, Boot, Berg",
        "Ruderboot, Boot, Berg",
        "Bucht, Gipfel",
        "Berg",
    ];
    assert_eq!(kind_of(&lake), Some(DayKind::Mountains));
    // One photo of the day tells which water it is.
    let sea = [&lake[..], &["Meer"]].concat();
    assert_eq!(kind_of(&sea), None);
    assert_eq!(kind_of(&["Boot, Berg", "Hafen, Berg", "Berg"]), None);
}

#[test]
fn two_words_of_buildings_are_a_town() {
    let town = [
        "Straße, Häuser, Berg",
        "Kirche, Gebäude, Berg",
        "Burg, Straßen, Berg",
    ];
    assert_eq!(kind_of(&town), None);
    let one = [
        "Kirche, Berg",
        "Burg, Berg",
        "Häuser, Haus, Berg",
        "Kirche, Kirchen, Berg",
    ];
    assert_eq!(kind_of(&one), Some(DayKind::Mountains));
}

#[test]
fn words_that_only_sound_like_town_or_sea_are_neither() {
    for word in [
        "Zeltplatz",
        "Parkplatz",
        "Flughafen",
        "Wolkenmeer",
        "Nebelmeer",
        "Domino",
        "Bootcamp",
        "Ortler",
        "Platzregen",
    ] {
        let words = format!("{word}, Berg");
        assert_eq!(
            kind_of(&[words.as_str(); 4]),
            Some(DayKind::Mountains),
            "{word}"
        );
    }
}

#[test]
fn skiing_beside_a_village_or_a_town_stays_skiing() {
    assert_eq!(
        kind_of(&[
            "Skifahrer, Dorf",
            "Altstadt, Berg",
            "Gasse, Schnee",
            "Platz"
        ]),
        Some(DayKind::Ski)
    );
    let bike = ["Fahrrad, Hafen", "Fahrrad, Meer", "Strand, Berg"];
    assert_eq!(kind_of(&bike), Some(DayKind::Bike));
}

#[test]
fn a_folder_that_is_always_outdoors_stays_so_by_the_sea() {
    let mut photos = seen(&["Hafen, Berg", "Meer, Berg", "Strand, Berg", "Boot"]);
    photos[1].always_outdoor = true;
    assert_eq!(found(photos), [(day(), DayKind::Outdoors, vec![2])]);
}

#[test]
fn a_page_or_a_screen_tells_neither_of_town_nor_of_the_mountains() {
    let mut words = vec!["Berg"; 3];
    words.extend(["Stadt, Screenshot"; 5]);
    assert_eq!(kind_of(&words), Some(DayKind::Mountains));
}
