use core_track::Activity::{self, *};
use time::Duration;
use uuid::Uuid;

use crate::describe::Shows;
use crate::review::testing::numbers;
use crate::review::testing::*;
use crate::review::*;
use crate::when::LocalTime;

fn outdoor(input: &ReviewInput) -> Outline {
    outlined(input, ReviewKind::Outdoor)
}

/// Rounds from home, each on a day of the year with so many photos.
fn rounds(activity: Activity, days: &[(i64, u128)]) -> ReviewInput {
    let mut input = at_home();
    add_rounds(&mut input, 1, activity, days);
    input
}

fn add_rounds(input: &mut ReviewInput, id: u128, activity: Activity, days: &[(i64, u128)]) {
    for (id, &(day, photos)) in (id..).zip(days) {
        let day = date(1, 1) + Duration::days(day);
        add_tour(input, tour(id, activity, day, [HOME, HOME]), photos);
    }
}

#[test]
fn three_days_with_photos_are_a_group() {
    let few = outdoor(&rounds(Hike, &[(0, 2), (9, 2)]));
    assert!(few.chapters.is_empty());
    assert_eq!(numbers(&few.between), [1, 2]);
    // A day without photos is none of the three.
    let few = outdoor(&rounds(Hike, &[(0, 2), (9, 2), (12, 0)]));
    assert!(few.chapters.is_empty());
    let group = outdoor(&rounds(Hike, &[(0, 2), (9, 2), (12, 1), (13, 0)]));
    assert_eq!(group.chapters.len(), 1);
    assert_eq!(group.chapters[0].kind, ChapterKind::Group);
    assert_eq!(group.chapters[0].days.len(), 3);
    assert_eq!(numbers(&group.between), [4]);
}

#[test]
fn ten_good_photos_are_a_group() {
    let input = rounds(Hike, &[(0, 9)]);
    assert!(outdoor(&input).chapters.is_empty());
    let mut input = rounds(Hike, &[(0, 10)]);
    assert_eq!(outdoor(&input).chapters.len(), 1);
    // One of them is no use.
    let last = input.photos.len() - 1;
    input.photos[last].offer.shows = Some(Shows::Other);
    assert!(outdoor(&input).chapters.is_empty());
    input.photos[last].offer.shows = None;
    assert_eq!(outdoor(&input).chapters.len(), 1);
    // Two of a burst are one.
    let before = input.photos[last - 1].offer.taken.0;
    input.photos[last].offer.taken = LocalTime(before + 180_000);
    assert!(outdoor(&input).chapters.is_empty());
    input.photos[last].offer.taken = LocalTime(before + 180_001);
    assert_eq!(outdoor(&input).chapters.len(), 1);
}

#[test]
fn days_of_a_group_are_at_most_five_weeks_apart() {
    let near = outdoor(&rounds(Hike, &[(0, 1), (35, 1), (70, 1)]));
    assert_eq!(near.chapters.len(), 1);
    let far = outdoor(&rounds(Hike, &[(0, 1), (35, 1), (71, 1)]));
    assert!(far.chapters.is_empty());
}

#[test]
fn each_kind_has_its_own_groups_and_flights_are_one() {
    let mut input = rounds(Hike, &[(0, 1), (1, 1)]);
    add_rounds(&mut input, 11, Bike, &[(0, 1), (1, 1)]);
    assert!(outdoor(&input).chapters.is_empty());
    // On the road or beside it: by bike.
    add_rounds(&mut input, 21, Mtb, &[(2, 1)]);
    assert_eq!(titles_of(&outdoor(&input)), ["Mit dem Rad im Januar"]);

    let mut input = at_home();
    for (id, day) in (1..).zip([1, 8, 15]) {
        let flight = flight(id, date(5, day), HOME);
        let of = PhotoFrom::Flight(flight.values.id);
        let views = views(id * 100, date(5, day), 1, "Himmel", HOME);
        input.photos.extend(from(views, of));
        input.flights.push(flight);
    }
    let outline = outdoor(&input);
    assert_eq!(titles_of(&outline), ["Fliegen im Mai"]);
    let days = &outline.chapters[0].days;
    assert!(days.iter().all(|day| day.what == DayKind::Flight));
    assert_eq!(numbers(days.iter().flat_map(|day| &day.flights)), [1, 2, 3]);
}

#[test]
fn two_tours_of_a_day_are_one_day() {
    let input = rounds(Hike, &[(0, 2), (0, 0), (3, 1), (5, 1)]);
    let outline = outdoor(&input);
    assert_eq!(outline.chapters[0].days.len(), 3);
    assert_eq!(numbers(&outline.chapters[0].days[0].tours), [1, 2]);
    assert!(outline.between.is_empty());
}

#[test]
fn a_day_of_skiing_with_a_party_and_a_short_round_has_both() {
    let day = date(2, 10);
    let mut input = at_home();
    input.photos.extend(views(1, day, 12, "Skitour", km(60.0)));
    input.photos.extend(from(
        views(101, day, 2, "Weg", HOME),
        PhotoFrom::Tour(Uuid::from_u128(7)),
    ));
    input.tours.push(tour(7, Hike, day, [HOME, HOME]));
    let mut party = people(201, day, 5, HOME);
    for photo in &mut party {
        photo.offer.taken.0 += 10 * 3_600_000;
    }
    input.photos.extend(party);

    let outline = outdoor(&input);
    assert_eq!(titles_of(&outline), ["Auf Ski im Februar"]);
    let days = &outline.chapters[0].days;
    assert_eq!((days.len(), days[0].what), (1, DayKind::Ski));
    assert_eq!(numbers(&days[0].photos), (1..=12).collect::<Vec<_>>());
    assert_eq!(numbers(&outline.between), [7]);
    // The party is what the family did in that month.
    let mixed = outlined(&input, ReviewKind::Mixed);
    assert_eq!(titles_of(&mixed), ["Auf Ski im Februar", "Februar"]);
    assert_eq!(
        numbers(&mixed.chapters[1].days[0].photos),
        [201, 202, 203, 204, 205]
    );
}

/// Groups of three days, six weeks apart, with so many photos a day: by turns of
/// two kinds.
fn many(photos: &[u128]) -> ReviewInput {
    let mut input = at_home();
    for (i, &photos) in (0..).zip(photos) {
        let begin = i as i64 / 2 * 42 + i as i64 % 2 * 10;
        let days: Vec<_> = (0..3).map(|day| (begin + day, photos)).collect();
        let activity = if i % 2 == 0 { Hike } else { Bike };
        add_rounds(&mut input, i * 10 + 1, activity, &days);
    }
    input
}

#[test]
fn of_more_than_ten_the_smallest_neighbours_of_a_kind_become_one() {
    assert_eq!(outdoor(&many(&[2; 10])).chapters.len(), 10);
    let mut photos = [3; 12];
    // The bike tours of the second and third time, and the hikes of the last two.
    (photos[3], photos[5]) = (1, 1);
    (photos[8], photos[10]) = (2, 2);
    let outline = outdoor(&many(&photos));
    assert_eq!(outline.chapters.len(), 10);
    let six = outline
        .chapters
        .iter()
        .filter(|chapter| chapter.days.len() == 6);
    let tours = six.map(|chapter| numbers(chapter.days.iter().flat_map(|day| &day.tours)));
    let tours: Vec<_> = tours.collect();
    assert_eq!(
        tours,
        [[31, 32, 33, 51, 52, 53], [81, 82, 83, 101, 102, 103]]
    );
    assert!(outline.between.is_empty());
}

#[test]
fn journeys_are_not_joined_even_if_there_are_too_many() {
    let mut input = at_home();
    for i in 0..12 {
        for day in 0..2 {
            let day = date(1, 1) + Duration::days(i * 7 + day);
            let id = u128::from(day.ordinal());
            let place = km(200.0 + 10.0 * i as f64);
            add_tour(&mut input, tour(id, Hike, day, [place; 2]), 2);
        }
    }
    add_rounds(&mut input, 500, Bike, &[(100, 1), (101, 1), (102, 1)]);
    add_rounds(&mut input, 510, Bike, &[(150, 1), (151, 1), (152, 1)]);
    add_rounds(&mut input, 520, Longboard, &[(150, 1), (151, 1), (152, 1)]);
    assert_eq!(outdoor(&input).chapters.len(), 14);
}

#[test]
fn a_recorded_tour_gives_its_day_the_name() {
    let mut input = rounds(SkiTour, &[(0, 1), (3, 1), (5, 1)]);
    input
        .photos
        .extend(views(5000, date(1, 1), 9, "Skitour", km(50.0)));
    let outline = outdoor(&input);
    assert_eq!(titles_of(&outline), ["Skitouren im Januar"]);
    assert_eq!(outline.chapters[0].days[0].photos.len(), 10);
}

#[test]
fn a_day_with_only_screenshots_is_none_of_a_group() {
    let mut input = rounds(Hike, &[(0, 2), (9, 2), (12, 7)]);
    assert_eq!(outdoor(&input).chapters[0].days.len(), 3);
    for photo in input.photos.iter_mut().rev().take(7) {
        photo.words = ["Fahrradtour", "Smartphone", "Statistik"]
            .map(str::to_owned)
            .into();
    }
    assert!(outdoor(&input).chapters.is_empty());
}

/// One hike with so many good photos and these notes.
fn hike(photos: u128, notes: &[&str]) -> ReviewInput {
    let mut input = rounds(Hike, &[(0, photos)]);
    input.tours[0].notes = notes.iter().map(|note| (*note).to_owned()).collect();
    input
}

/// A flight on a day of the year with so many photos, in the afternoon.
fn add_flight(input: &mut ReviewInput, id: u128, day: i64, photos: u128) {
    let day = date(1, 1) + Duration::days(day);
    let flight = flight(id, day, HOME);
    let mut views = views(id * 100, day, photos, "Himmel", HOME);
    for photo in &mut views {
        photo.offer.taken.0 += 4 * 3_600_000;
    }
    let of = PhotoFrom::Flight(flight.values.id);
    input.photos.extend(from(views, of));
    input.flights.push(flight);
}

#[test]
fn a_day_with_a_note_needs_four_good_photos() {
    let chapters = |photos, notes: &[&str]| outdoor(&hike(photos, notes)).chapters.len();
    assert_eq!(chapters(4, &["Schön war es"]), 1);
    assert_eq!(chapters(3, &["Schön war es"]), 0);
    assert_eq!(chapters(9, &[]), 0);
    assert_eq!(chapters(9, &[" "]), 0);
    // Of two days one has it.
    let mut input = rounds(Hike, &[(0, 2), (9, 2)]);
    input.tours[1].notes = vec!["Schön war es".into()];
    assert_eq!(outdoor(&input).chapters[0].days.len(), 2);
}

#[test]
fn a_hike_with_a_flight_is_one_day_of_four_good_photos() {
    for (of_hike, of_flight, found) in [(4, 0, true), (2, 2, true), (0, 4, true), (2, 1, false)] {
        let mut input = hike(of_hike, &[]);
        add_flight(&mut input, 50, 0, of_flight);
        let outline = outdoor(&input);
        assert_eq!(
            outline.chapters.len(),
            usize::from(found),
            "{of_hike} {of_flight}"
        );
        if let Some(chapter) = outline.chapters.first() {
            assert_eq!(chapter.days.len(), 1);
            assert_eq!(numbers(&chapter.days[0].tours), [1]);
            assert_eq!(numbers(&chapter.days[0].flights), [50]);
            assert_eq!(chapter.days[0].photos.len(), 4);
            assert!(outline.between.is_empty());
        } else {
            assert_eq!(numbers(&outline.between), [1, 50]);
        }
    }
    // On another day it says nothing.
    let mut input = hike(9, &[]);
    add_flight(&mut input, 50, 1, 0);
    assert!(outdoor(&input).chapters.is_empty());
}

#[test]
fn a_group_takes_the_flight_or_the_hike_of_its_days_that_is_in_none() {
    let mut input = rounds(Hike, &[(0, 2), (9, 2), (12, 2)]);
    add_flight(&mut input, 50, 9, 1);
    let outline = outdoor(&input);
    assert_eq!(outline.chapters.len(), 1);
    assert_eq!(numbers(&outline.chapters[0].days[1].flights), [50]);
    assert_eq!(outline.chapters[0].days[1].photos.len(), 3);
    // Three days of flying are a group of their own.
    add_flight(&mut input, 51, 10, 1);
    add_flight(&mut input, 52, 11, 1);
    let outline = outdoor(&input);
    assert_eq!(outline.chapters.len(), 2);
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    assert_eq!(numbers(days.flat_map(|day| &day.flights)), [50, 51, 52]);
}
