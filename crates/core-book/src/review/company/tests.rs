use core_track::Activity::{Bike, Hike};
use time::Date;
use uuid::Uuid;

use crate::review::testing::*;
use crate::review::{ChapterKind, DayKind, Outline, PhotoFrom, ReviewInput, ReviewKind, outline};

const UNKNOWN: &str = "1 Unternehmung ohne bekannte Person fehlt im Familienbuch";
const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);
mod cases;

const ONE: &str = "1 Unternehmung mit nur einer bekannten Person fehlt im Familienbuch";

/// Puts them on the photos with these numbers.
fn meet(input: &mut ReviewInput, numbers: impl IntoIterator<Item = u128>, who: &[Uuid]) {
    let numbers: Vec<u128> = numbers.into_iter().collect();
    for photo in &mut input.photos {
        if numbers.contains(&photo.offer.id.as_u128()) {
            photo.offer.persons.extend(who);
        }
    }
}

/// A year in which both are known, and in no chapter for it.
fn named() -> ReviewInput {
    let mut input = at_home();
    input.photos.extend(people(800_000, date(1, 1), 1, HOME));
    meet(&mut input, [800_000], &[EMMA, OMA]);
    input
}

/// Three rides from one place to the next, with four photos each: 100 to 303.
fn ride() -> ReviewInput {
    let mut input = named();
    for (id, day) in (1..).zip([3, 4, 5]) {
        let north = 100.0 * id as f64;
        let ride = tour(id, Bike, date(8, day), [km(north), km(north + 100.0)]);
        add_tour(&mut input, ride, 4);
    }
    input
}

fn family(input: &ReviewInput) -> Outline {
    outlined(input, ReviewKind::Family)
}

fn shown(outline: &Outline) -> Vec<u128> {
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    numbers(days.flat_map(|day| &day.photos))
}

fn days_of(outline: &Outline) -> Vec<(Date, DayKind)> {
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    days.map(|day| (day.date, day.what)).collect()
}

#[test]
fn a_journey_alone_is_none_of_the_family() {
    let mut input = ride();
    // Beside the recording there are photos of the same journey.
    input.photos.extend(people(400, date(8, 4), 4, km(250.0)));
    meet(&mut input, (100..=303).chain(400..=403), &[EMMA]);
    let outline = family(&input);
    assert!(outline.chapters.is_empty(), "{outline:?}");
    assert_eq!(outline.hints[0], ONE);
    for kind in [ReviewKind::Outdoor, ReviewKind::Mixed] {
        let outline = outlined(&input, kind);
        assert_eq!(outline.chapters[0].kind, ChapterKind::Journey);
        assert!(outline.hints.is_empty());
    }
}

#[test]
fn two_on_any_days_of_a_journey_make_it_one_of_the_family() {
    let mut input = ride();
    meet(&mut input, 100..=203, &[EMMA]);
    // Never on the same photo, nor on the same day.
    meet(&mut input, [303], &[OMA]);
    let outline = family(&input);
    assert_eq!(outline.chapters[0].kind, ChapterKind::Journey);
    assert_eq!(shown(&outline).len(), 9);
    assert!(outline.hints.is_empty());
}

#[test]
fn a_journey_alone_with_too_little_for_a_chapter_is_in_no_month_either() {
    let mut input = ride();
    meet(&mut input, [100, 200], &[EMMA]);
    input.photos.extend(people(400, date(8, 4), 1, km(250.0)));
    input.photos.extend(people(500, date(8, 20), 4, HOME));
    let outline = family(&input);
    assert_eq!(shown(&outline), [500, 501, 502, 503]);
    assert_eq!(outline.hints, [ONE]);
}

#[test]
fn a_chosen_one_on_three_photos_is_enough_for_a_journey() {
    let mut input = ride();
    meet(&mut input, [100, 101, 200, 300], &[EMMA]);
    let chapters = |input: &ReviewInput, persons: &[Uuid]| {
        let mut order = order(ReviewKind::Family);
        order.persons = persons.to_vec();
        outline(input, &order).chapters.len()
    };
    assert_eq!(chapters(&input, &[]), 0);
    assert_eq!(chapters(&input, &[OMA]), 0);
    assert_eq!(chapters(&input, &[OMA, EMMA]), 1);
    // Two photos of the chosen one are too few, whoever nobody knows is there.
    let mut few = ride();
    meet(&mut few, [100, 200], &[EMMA]);
    few.photos.extend(people(400, date(8, 4), 4, km(250.0)));
    assert_eq!(chapters(&few, &[EMMA]), 0);
    // It holds for a single day as well.
    let mut day = named();
    add_tour(&mut day, tour(1, Hike, date(8, 3), [km(60.0); 2]), 4);
    meet(&mut day, 100..=103, &[EMMA]);
    assert_eq!(chapters(&day, &[EMMA]), 1);
    assert_eq!(chapters(&day, &[OMA]), 0);
}

#[test]
fn a_day_outdoors_alone_is_in_no_month() {
    let mut input = named();
    add_tour(&mut input, tour(1, Hike, date(5, 3), [km(60.0); 2]), 4);
    add_tour(&mut input, tour(2, Hike, date(5, 17), [km(60.0); 2]), 4);
    let ski = views(300, date(5, 28), 4, "Skitour", km(70.0));
    input.photos.extend(ski);
    meet(&mut input, (100..=103).chain(300..=303), &[EMMA]);
    meet(&mut input, 200..=202, &[EMMA]);
    meet(&mut input, [203], &[OMA]);
    let outline = family(&input);
    assert_eq!(shown(&outline), [200, 201, 202, 203]);
    assert_eq!(days_of(&outline), [(date(5, 17), DayKind::Away)]);
    let hint = "2 Unternehmungen mit nur einer bekannten Person fehlen im Familienbuch";
    assert_eq!(outline.hints, [hint]);
    // The day nobody recorded can still be told.
    let loose: Vec<Date> = outline.loose.iter().map(|day| day.date).collect();
    assert_eq!(loose, [date(5, 28)]);
}

#[test]
fn what_else_was_that_day_stays() {
    let mut input = named();
    add_tour(&mut input, tour(1, Bike, date(5, 3), [HOME; 2]), 4);
    meet(&mut input, 100..=103, &[EMMA]);
    input.photos.extend(people(500, date(5, 3), 4, HOME));
    meet(&mut input, 500..=503, &[OMA]);
    assert_eq!(shown(&family(&input)), [500, 501, 502, 503]);
}

#[test]
fn one_alone_in_town_or_at_home_is_family() {
    let mut input = named();
    for (id, day, place) in [
        (100, date(5, 3), km(100.0)),
        (200, date(5, 20), HOME),
        // A journey to a city.
        (300, date(8, 3), km(300.0)),
        (400, date(8, 4), km(300.0)),
    ] {
        input.photos.extend(people(id, day, 4, place));
        meet(&mut input, id..id + 4, &[EMMA]);
    }
    let outline = family(&input);
    assert_eq!(shown(&outline).len(), 16);
    assert_eq!(outline.chapters.len(), 2);
    assert!(outline.hints.is_empty());
}

#[test]
fn as_long_as_not_two_are_named_all_is_as_it_was() {
    let mut input = at_home();
    for day in [3, 4] {
        let mut photos = people(100 * u128::from(day), date(8, day), 4, km(200.0));
        for photo in &mut photos {
            photo.words.push("Gipfel".into());
        }
        input.photos.extend(photos);
    }
    let outline = family(&input);
    assert_eq!(outline.chapters[0].kind, ChapterKind::Journey);
    assert!(outline.hints.is_empty());
    // One is named, elsewhere, and then another.
    input.photos.extend(people(900, date(2, 1), 1, HOME));
    meet(&mut input, [900], &[EMMA]);
    let outline = family(&input);
    assert_eq!(outline.chapters.len(), 1);
    assert!(outline.hints.is_empty());
    meet(&mut input, [900], &[OMA]);
    let outline = family(&input);
    assert!(outline.chapters.is_empty());
    assert_eq!(outline.hints[0], UNKNOWN);
}

#[test]
fn a_name_outside_the_period_changes_nothing() {
    let mut input = at_home();
    let mut photos = people(100, date(8, 3), 4, km(60.0));
    for photo in &mut photos {
        photo.words.push("Gipfel".into());
    }
    input.photos.extend(photos);
    input.photos.extend(people(900, date(2, 1), 1, HOME));
    meet(&mut input, [900], &[EMMA, OMA]);
    let mut order = order(ReviewKind::Family);
    assert!(outline(&input, &order).chapters.is_empty());
    order.from = date(3, 1);
    assert_eq!(outline(&input, &order).chapters.len(), 1);
}

#[test]
fn a_day_of_two_recordings_is_one_day() {
    let mut input = named();
    add_tour(&mut input, tour(1, Hike, date(5, 3), [km(60.0); 2]), 4);
    add_tour(&mut input, tour(2, Bike, date(5, 3), [km(60.0); 2]), 4);
    meet(&mut input, (100..=103).chain(200..=203), &[EMMA]);
    assert_eq!(family(&input).hints[0], ONE);
    let of_second =
        |photo: &&mut crate::review::ReviewPhoto| photo.from == PhotoFrom::Tour(Uuid::from_u128(2));
    for photo in input.photos.iter_mut().filter(of_second) {
        photo.offer.persons = vec![OMA];
    }
    assert_eq!(shown(&family(&input)).len(), 8);
}
