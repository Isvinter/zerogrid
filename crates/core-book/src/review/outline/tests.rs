use std::collections::HashSet;
use std::time::{Duration, Instant};

use core_track::Activity;
use time::Month;

use super::*;
use crate::describe::Shows;
use crate::review::testing::*;
use crate::review::{PhotoFrom, Standing};
use crate::when::LocalTime;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);
const KINDS: [ReviewKind; 3] = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];

/// A year with something of everything.
fn full() -> ReviewInput {
    let mut input = at_home();
    let mut id = 1;
    let mut add = |activity, month, day, places, photos| {
        add_tour(
            &mut input,
            tour(id, activity, date(month, day), places),
            photos,
        );
        id += 1;
    };
    // To the sea and back, rounds after work, two days in the mountains.
    add(Activity::Bike, 8, 3, [HOME, km(80.0)], 3);
    add(Activity::Bike, 8, 4, [km(80.0), km(170.0)], 5);
    add(Activity::Bike, 8, 6, [km(170.0), HOME], 0);
    for day in 1..=20 {
        add(Activity::Bike, 5, day, [HOME, HOME], 0);
    }
    for day in [2, 9, 16, 23] {
        add(Activity::Hike, 9, day, [km(60.0); 2], 4);
    }
    // A single day, and one that was recorded.
    let photos = views(55_000, date(11, 10), 4, "Berg", km(70.0));
    input.photos.extend(photos);
    let photos = views(56_000, date(9, 9), 3, "Berg", km(60.0));
    input.photos.extend(photos);
    let hike = input.photos.last_mut().unwrap();
    hike.offer.persons = vec![EMMA, OMA];
    for (i, day) in (0..).zip([5, 6, 12, 20]) {
        let photos = views(50_000 + 100 * i, date(2, day), 6, "Skitour", km(170.0));
        input.photos.extend(photos);
    }
    for day in 1..=9 {
        let id = 60_000 + 100 * u128::from(day);
        input.photos.extend(people(id, date(12, day), 2, HOME));
    }
    for day in 10..=12 {
        let id = 60_000 + 100 * u128::from(day);
        input.photos.extend(people(id, date(4, day), 5, km(400.0)));
    }
    let flight = flight(500, date(7, 1), km(50.0));
    input.flights.push(flight);
    input
}

#[test]
fn an_empty_year_is_an_empty_outline() {
    for kind in KINDS {
        let outline = outlined(&ReviewInput::default(), kind);
        assert_eq!(outline.version, OUTLINE_VERSION);
        assert!(outline.chapters.is_empty() && outline.between.is_empty());
        assert_eq!(
            outline.hints,
            ["In diesem Zeitraum gibt es nicht genug für ein Kapitel"]
        );
    }
}

#[test]
fn a_full_year_has_its_chapters_in_the_order_of_time() {
    let input = full();
    let outdoor = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(
        titles_of(&outdoor),
        [
            "Auf Ski, 5. – 6. Februar",
            "Auf Ski, 12. – 20. Februar",
            "Mit dem Rad im August",
            "Zu Fuß im September"
        ]
    );
    let of_may: Vec<u128> = (4..=23).collect();
    assert_eq!(numbers(&outdoor.between), [&of_may[..], &[500]].concat());
    assert_eq!(outdoor.between.last(), Some(&Uuid::from_u128(500)));
    let mixed = outlined(&input, ReviewKind::Mixed);
    assert_eq!(titles_of(&mixed).last(), Some(&"Dezember"));
    assert_eq!(titles_of(&mixed)[2], "Unterwegs im April");
    let family = outlined(&input, ReviewKind::Family);
    assert_eq!(titles_of(&family), ["Unterwegs im April", "Dezember"]);
    assert!(family.between.is_empty());
    for outline in [&outdoor, &mixed, &family] {
        let firsts = outline.chapters.iter().map(|chapter| chapter.days[0].date);
        assert!(firsts.is_sorted());
        for chapter in &outline.chapters {
            assert!(chapter.ticked && chapter.keywords.is_empty());
            assert!(dates(chapter).is_sorted_by(|a, b| a < b));
            assert!(chapter.days.iter().all(|day| day.ticked));
        }
        assert!(outline.hints.is_empty());
    }
}

#[test]
fn everything_is_in_at_most_one_place() {
    let input = full();
    for kind in KINDS {
        let outline = outlined(&input, kind);
        let days = || outline.chapters.iter().flat_map(|chapter| &chapter.days);
        let photos = days().chain(&outline.loose).flat_map(|day| &day.photos);
        let photos: Vec<_> = photos.collect();
        let recorded = days().flat_map(|day| day.tours.iter().chain(&day.flights));
        let recorded: Vec<_> = recorded.chain(&outline.between).collect();
        let ids: Vec<_> = outline.chapters.iter().map(|chapter| &chapter.id).collect();
        for all in [&photos, &recorded, &ids] {
            assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        }
        if kind != ReviewKind::Family {
            assert_eq!(recorded.len(), input.tours.len() + input.flights.len());
        }
    }
}

#[test]
fn the_order_of_the_input_changes_nothing() {
    let mut input = full();
    let before = KINDS.map(|kind| outlined(&input, kind));
    input.tours.reverse();
    input.photos.reverse();
    let half = input.photos.len() / 2;
    input.photos.rotate_left(half);
    assert!(before == KINDS.map(|kind| outlined(&input, kind)));
}

#[test]
fn what_is_left_out_is_nowhere_and_part_of_a_drive_stays() {
    let mut input = at_home();
    for (id, day) in (1..).zip([1, 8, 15, 22]) {
        let hike = tour(id, Activity::Hike, date(5, day), [HOME, HOME]);
        add_tour(&mut input, hike, 1);
    }
    input
        .photos
        .retain(|photo| photo.from != PhotoFrom::Tour(Uuid::from_u128(4)));
    input.tours[3].standing = Standing::LeftOut;
    input.tours[0].standing = Standing::PartlyCar;
    let outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(outline.chapters[0].days.len(), 3);
    assert!(outline.between.is_empty());
    assert_eq!(
        outline.hints,
        ["1 Tour fällt auf und fehlt im Rückblick, bis sie geklärt ist"]
    );
    input.tours[1].standing = Standing::LeftOut;
    let outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(numbers(&outline.between), [1, 3]);
    assert!(outline.hints[0].starts_with("2 Touren fallen auf"));
}

#[test]
fn photos_nobody_has_labelled_are_told() {
    let mut input = full();
    for (unlabelled, told) in [
        (1, "1 Foto ist noch nicht eingeordnet"),
        (40, "40 Fotos sind noch nicht eingeordnet"),
    ] {
        input.unlabelled = unlabelled;
        let hints = outlined(&input, ReviewKind::Outdoor).hints;
        assert!(hints.len() == 1 && hints[0].starts_with(told), "{hints:?}");
    }
}

#[test]
fn a_month_has_four_good_photos_of_people() {
    let months = |input: &ReviewInput| {
        let outline = outlined(input, ReviewKind::Mixed);
        let chapters = outline.chapters.into_iter();
        chapters
            .filter(|chapter| matches!(chapter.kind, ChapterKind::Month { .. }))
            .collect::<Vec<_>>()
    };
    let mut input = at_home();
    input.photos.extend(people(1, date(4, 5), 2, HOME));
    input.photos.extend(people(11, date(4, 20), 1, km(100.0)));
    assert!(months(&input).is_empty());
    input.photos.extend(people(21, date(4, 30), 1, HOME));
    let found = months(&input);
    let april = ChapterKind::Month {
        year: 2030,
        month: 4,
    };
    assert_eq!((found.len(), found[0].kind), (1, april));
    let kinds: Vec<_> = found[0].days.iter().map(|day| day.what).collect();
    assert_eq!(kinds, [DayKind::Home, DayKind::Away, DayKind::Home]);
    // Another one in the same burst is none more, nor is one that is no use.
    let last = input.photos.len() - 1;
    input.photos[last].offer.taken = LocalTime(at(date(4, 5), 600).0 + 60_000);
    assert!(months(&input).is_empty());
    input.photos[last].offer.taken = at(date(4, 6), 600);
    input.photos[last].offer.shows = Some(Shows::Other);
    assert!(months(&input).is_empty());
}

#[test]
fn a_month_that_is_there_twice_has_its_year() {
    let mut input = at_home();
    input.photos.extend(people(1, date(5, 20), 5, HOME));
    let next = Date::from_calendar_date(2031, Month::May, 3).unwrap();
    input.photos.extend(people(11, next, 5, HOME));
    let mut order = order(ReviewKind::Family);
    (order.from, order.to) = (date(5, 15), next);
    assert_eq!(
        titles_of(&outline(&input, &order)),
        ["Mai 2030", "Mai 2031"]
    );
}

#[test]
fn a_book_for_the_family_has_nobody_unknown_from_a_tour() {
    let mut input = at_home();
    for (id, day) in (1..).zip([3, 4]) {
        let hike = tour(id, Activity::Hike, date(8, day), [km(200.0); 2]);
        add_tour(&mut input, hike, 3);
    }
    for photo in &mut input.photos {
        photo.offer.people = 2;
    }
    let photos = |input: &ReviewInput| {
        let outline = outlined(input, ReviewKind::Family);
        let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
        numbers(
            days.flat_map(|day| &day.photos)
                .filter(|id| id.as_u128() < 1000),
        )
    };
    assert!(photos(&input).is_empty());
    for photo in &mut input.photos {
        if [101, 102, 200, 202].contains(&photo.offer.id.as_u128()) {
            photo.offer.persons = vec![EMMA, OMA];
        }
    }
    assert_eq!(photos(&input), [101, 102, 200, 202]);
}

#[test]
fn days_outside_the_period_are_not_in_it() {
    let input = full();
    let mut order = order(ReviewKind::Mixed);
    (order.from, order.to) = (date(8, 4), date(9, 9));
    let outline = outline(&input, &order);
    let days = outline.chapters.iter().flat_map(dates);
    assert!(
        days.into_iter()
            .all(|day| (order.from..=order.to).contains(&day))
    );
    assert_eq!(titles_of(&outline), ["Mit dem Rad im August"]);
    assert_eq!(numbers(&outline.between), [24, 25]);
}

#[test]
fn chapters_keep_their_id_and_an_outline_can_be_stored() {
    let input = full();
    let before = outlined(&input, ReviewKind::Mixed);
    let json = serde_json::to_string(&before).unwrap();
    assert!(serde_json::from_str::<Outline>(&json).unwrap() == before);
    assert!(json.contains("\"what\":{\"tour\":\"bike\"}"), "{json}");
    assert!(json.contains("\"kind\":{\"month\":{\"year\":2030,\"month\":12}}"));
    let order = order(ReviewKind::Mixed);
    let json = serde_json::to_string(&order).unwrap();
    assert!(serde_json::from_str::<ReviewOrder>(&json).unwrap() == order);
}

#[test]
fn nothing_private_is_in_the_debug_output() {
    let mut outline = outlined(&full(), ReviewKind::Mixed);
    outline.hints = vec!["Geheimnis".into()];
    outline.chapters[0].keywords = "Geheimnis".into();
    let told = format!("{outline:?} {:?}", order(ReviewKind::Mixed));
    for private in ["eheim", "2030", "Rad", "August", "Dezember"] {
        assert!(!told.contains(private), "{private}: {told}");
    }
    assert!(
        told.contains("Journey") && told.contains("between: 21, loose: 1"),
        "{told}"
    );
}

#[test]
fn a_thousand_tours_and_forty_thousand_photos_take_no_time() {
    let mut input = ReviewInput::default();
    let day = |i: u128| date(1, 1) + time::Duration::days((i % 365) as i64);
    for i in 0..1000 {
        let place = km((i % 7 * 30) as f64);
        let mut tour = tour(i + 1, Activity::ALL[i as usize % 6], day(i), [place; 2]);
        tour.line = vec![tour.line[0]; 2000];
        add_tour(&mut input, tour, 10);
    }
    let words = ["Berg", "Skitour", "Kirche", "Zelt", "Himmel", "Fahrrad"];
    for i in 0..3000 {
        let place = km((i % 11 * 40) as f64);
        let word = words[i as usize % 6];
        input
            .photos
            .extend(views(1_000_000 + 10 * i, day(i), 5, word, place));
        input
            .photos
            .extend(people(2_000_000 + 10 * i, day(i), 5, place));
    }
    assert_eq!(input.photos.len(), 40_000);
    for photo in &mut input.photos {
        let more = "Himmel Wolke Straßenschild Dorfplatz Brücke Abendsonne Menschengruppe";
        photo.words.extend(more.split(' ').map(str::to_owned));
    }
    for kind in KINDS {
        let start = Instant::now();
        let outline = outlined(&input, kind);
        let limit = if cfg!(debug_assertions) { 20 } else { 2 };
        let took = start.elapsed();
        assert!(took < Duration::from_secs(limit), "{kind:?}: {took:?}");
        assert!(!outline.chapters.is_empty());
    }
}

#[test]
fn days_outdoors_that_are_in_no_chapter_are_loose() {
    let mut input = at_home();
    let mut add = |id, month, day, word, place| {
        let photos = views(id, date(month, day), 4, word, place);
        input.photos.extend(photos);
    };
    add(1, 8, 10, "Berg", km(70.0));
    add(11, 2, 3, "Skitour", km(70.0));
    // In a chapter of three days.
    for (id, day) in [(21, 1), (31, 8), (41, 15)] {
        add(id, 6, day, "Zelt", km(70.0));
    }
    // Beside a hike of that day, and beside a ride.
    add(51, 11, 3, "Berg", km(70.0));
    add(61, 11, 9, "Berg", km(70.0));
    let hike = tour(1, Activity::Hike, date(11, 3), [km(70.0); 2]);
    input.tours.push(hike);
    let ride = tour(2, Activity::Bike, date(11, 9), [HOME, HOME]);
    input.tours.push(ride);
    for kind in KINDS {
        let mut order = order(kind);
        let loose = outline(&input, &order).loose;
        let days: Vec<_> = loose.iter().map(|day| (day.date, day.what)).collect();
        let few = [
            (date(2, 3), DayKind::Ski),
            (date(8, 10), DayKind::Mountains),
            (date(11, 9), DayKind::Mountains),
        ];
        if kind == ReviewKind::Family {
            // It has no groups.
            assert_eq!(days.len(), 6);
        } else {
            assert_eq!(days, few);
        }
        assert_eq!(numbers(&loose[0].photos), [11, 12, 13, 14]);
        assert!(loose.iter().all(|day| !day.ticked && day.tours.is_empty()));
        order.to = date(9, 30);
        let loose = outline(&input, &order).loose;
        assert!(loose.iter().all(|day| day.date <= order.to) && !loose.is_empty());
    }
}

#[test]
fn a_day_outdoors_in_a_month_of_the_family_is_not_loose() {
    let mut input = at_home();
    let mut photos = people(1, date(2, 3), 4, km(70.0));
    for photo in &mut photos {
        photo.words.push("Skitour".into());
    }
    input.photos.extend(photos);
    assert_eq!(outlined(&input, ReviewKind::Outdoor).loose.len(), 1);
    let family = outlined(&input, ReviewKind::Family);
    assert!(family.loose.is_empty());
    assert_eq!(family.chapters[0].days[0].what, DayKind::Ski);
}

#[test]
fn an_id_is_of_the_month_or_of_days_and_recordings() {
    let ids = |input: &ReviewInput| -> Vec<Uuid> {
        let chapters = outlined(input, ReviewKind::Mixed).chapters;
        chapters.iter().map(|chapter| chapter.id).collect()
    };
    let mut input = at_home();
    input.photos.extend(people(1, date(4, 5), 5, HOME));
    for (id, day) in (1..).zip([3, 10, 17]) {
        let hike = tour(id, Activity::Hike, date(8, day), [HOME, HOME]);
        add_tour(&mut input, hike, 1);
    }
    let before = ids(&input);
    assert_eq!(before.len(), 2);
    // One day more in the month, and another sport for a tour.
    input.photos.extend(people(11, date(4, 6), 1, HOME));
    input.photos.extend(people(21, date(4, 7), 1, km(70.0)));
    for tour in &mut input.tours {
        tour.activity = Activity::Bike;
    }
    assert_eq!(ids(&input), before);
}

#[test]
fn a_journey_to_a_city_below_hills_is_not_in_the_mountains() {
    let mut input = at_home();
    for (id, day) in [(100, 3), (200, 4), (300, 5)] {
        let mut photos = people(id, date(10, day), 4, km(700.0));
        for photo in &mut photos {
            photo.words.extend(["Altstadt".into(), "Berg".into()]);
        }
        input.photos.extend(photos);
    }
    let outdoor = outlined(&input, ReviewKind::Outdoor);
    assert!(outdoor.chapters.is_empty() && outdoor.loose.is_empty());
    for kind in [ReviewKind::Family, ReviewKind::Mixed] {
        let outline = outlined(&input, kind);
        assert_eq!(titles_of(&outline), ["Unterwegs im Oktober"]);
        assert!(
            outline.chapters[0]
                .days
                .iter()
                .all(|day| day.what == DayKind::Away)
        );
    }
    // A day of it in the mountains is one.
    for photo in &mut input.photos {
        if photo.offer.id.as_u128() / 100 == 2 {
            photo.words = vec!["Gipfel".into()];
        }
    }
    let outline = outlined(&input, ReviewKind::Mixed);
    let days: Vec<_> = outline.chapters[0]
        .days
        .iter()
        .map(|day| day.what)
        .collect();
    assert_eq!(days, [DayKind::Away, DayKind::Mountains, DayKind::Away]);
}

#[test]
fn who_may_find_the_places_near_home_in_the_book_is_told_so() {
    let told = "Das Zuhause ließ sich nicht sicher erkennen; Orte in seiner Nähe können im Buch \
        stehen.";
    let mut input = at_home();
    let sure = outlined(&input, ReviewKind::Mixed).hints;
    assert!(sure.iter().all(|hint| hint != told));
    for day in 1..=20 {
        let id = 1_000 + u128::from(day);
        input
            .photos
            .push(photo(id, at(date(8, day), 600), Some(km(300.0))));
    }
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let hints = outlined(&input, kind).hints;
        assert_eq!(
            hints.iter().filter(|hint| **hint == told).count(),
            1,
            "{hints:?}"
        );
    }
}
