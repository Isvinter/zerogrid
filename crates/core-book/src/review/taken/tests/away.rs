//! What is away for a while stays in the list and is not in the book.

use super::*;
use crate::review::testing::order;
use crate::review::{ChapterKind, expected_pages, renewed};

const SKI: usize = 1;
const HIKE: usize = 2;
const RIDE: usize = 3;

fn year() -> (ReviewInput, Outline) {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Outdoor);
    (input, outline)
}

/// As if all that is away had been deleted.
fn deleted(input: &ReviewInput) -> ReviewInput {
    let mut input = input.clone();
    input.away.photos.clear();
    input
        .tours
        .retain(|tour| tour.standing != Standing::LeftOut);
    input
}

#[test]
fn a_list_without_anything_that_is_away_is_the_same() {
    let (mut input, mut outline) = year();
    assert!(without_away(&outline, &input) == outline);
    // What is left out is so already, and what is in no list cannot be taken out.
    let camp = OutlineEdit::LeaveOut(At::Loose(date(5, 25)));
    change(&mut outline, &input, camp);
    unplug(&mut input, |photo| {
        let id = photo.offer.id.as_u128();
        id > 900_000 || (57_000..58_000).contains(&id)
    });
    assert!(without_away(&outline, &input) == outline);
}

#[test]
fn what_is_away_has_no_pages_and_is_in_no_number() {
    let (mut input, outline) = year();
    unplug(&mut input, is_of_folder);
    let here = without_away(&outline, &input);
    // The number of a chapter is that of the list.
    let ids = |outline: &Outline| outline.chapters.iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(ids(&here), ids(&outline));
    assert!(
        here.chapters[..2]
            .iter()
            .all(|chapter| chapter.days.is_empty())
    );
    let days = |outline: &Outline| outline.chapters[2..].iter().map(dates).collect::<Vec<_>>();
    assert!(days(&here) == days(&outline) && here.loose.is_empty());
    assert!(unrecorded_days(&here, &input).is_empty());

    let gone = deleted(&input);
    let fresh = outlined(&gone, ReviewKind::Outdoor);
    let order = order(ReviewKind::Outdoor);
    assert!(numbers(&input, &here) == numbers(&gone, &fresh));
    assert_eq!(
        expected_pages(&input, &here, &order),
        expected_pages(&gone, &fresh, &order)
    );
}

#[test]
fn a_day_of_which_a_part_is_away_has_the_rest() {
    let (mut input, outline) = year();
    // All of 12 February, and one of the 20th.
    unplug(&mut input, |photo| {
        let id = photo.offer.id.as_u128();
        (50_200..50_300).contains(&id) || id == 50_301
    });
    let here = without_away(&outline, &input);
    let ski = &here.chapters[SKI];
    assert_eq!(dates(ski), [date(2, 20)]);
    assert_eq!(ski.days[0].photos.len(), 5);
    assert_eq!(ski.title, "Auf Ski, 20. Februar");
}

#[test]
fn a_tour_that_stands_out_does_not_say_what_its_day_was() {
    let (mut input, mut outline) = year();
    stand_out(&mut input, 1);
    stand_out(&mut input, 3);
    stand_out(&mut input, JOURNEY);
    let own = OutlineEdit::Title {
        chapter: outline.chapters[HIKE].id,
        title: "Hüttentour".into(),
    };
    change(&mut outline, &input, own);
    outline.chapters[RIDE].days[0].ticked = false;
    let here = without_away(&outline, &input);
    let ride = &here.chapters[RIDE];
    // The one of the last day had no photos.
    assert_eq!(dates(ride), [date(8, 3), date(8, 4)]);
    let first = &ride.days[0];
    assert!(first.tours.is_empty() && first.photos.len() == 3 && !first.ticked);
    assert!(!first.what.is_recorded());
    assert_eq!(ride.title, "Unterwegs im August");
    // Without the tour nothing tells of the day in the middle.
    let hike = &here.chapters[HIKE];
    assert_eq!(dates(hike), [date(6, 12), date(6, 14)]);
    assert!(hike.days.iter().all(|day| !day.what.is_recorded()));
    assert_eq!(hike.title, "Hüttentour");

    // As if they had never been there.
    let gone = deleted(&input);
    let without = renewed(&outline, &gone, &order(ReviewKind::Outdoor));
    let of = |outline: &Outline| {
        let chapters = outline.chapters.iter().filter(|c| !c.days.is_empty());
        let chapters = chapters.map(|c| (c.id, c.title.clone(), c.days.clone()));
        chapters.collect::<Vec<_>>()
    };
    assert!(of(&here) == of(&without));
}

#[test]
fn a_month_has_only_what_is_there() {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Mixed);
    let mut input = input;
    unplug(&mut input, |photo| photo.offer.taken.date() == date(10, 5));
    let here = without_away(&outline, &input);
    let mut months = here.chapters.iter().filter(|c| c.title == "Oktober");
    let october = months.next().unwrap();
    assert!(matches!(october.kind, ChapterKind::Month { .. }));
    assert_eq!(dates(october), [date(10, 22)]);
}

#[test]
fn a_tour_without_values_has_no_pages_either() {
    let (mut input, mut outline) = year();
    change(&mut outline, &input, OutlineEdit::TickBetween(false));
    lose_values(&mut input, |id| [1, 3, JOURNEY, LONG, 5].contains(&id));
    let here = without_away(&outline, &input);
    let gone = [5, LONG].map(Uuid::from_u128);
    assert!(!here.between.iter().any(|id| gone.contains(id)));
    assert_eq!(here.between.len() + gone.len(), outline.between.len());
    // Its photos are there: a day nobody recorded.
    let ride = &here.chapters[RIDE];
    assert_eq!(dates(ride), [date(8, 3), date(8, 4)]);
    assert!(ride.days[0].tours.is_empty() && !ride.days[0].what.is_recorded());
    assert_eq!(dates(&here.chapters[HIKE]), [date(6, 12), date(6, 14)]);

    // No number has them.
    let mut without = input.clone();
    without.away.recordings.clear();
    assert!(numbers(&input, &here) == numbers(&without, &here));
    let renewed = renewed(&outline, &without, &order(ReviewKind::Outdoor));
    assert!(renewed.between == here.between);
}

/// One in between has no day that could be away.
#[test]
fn only_one_in_between_is_taken_out_too() {
    let (input, outline) = year();
    for loses in [true, false] {
        let mut input = input.clone();
        match loses {
            true => lose_values(&mut input, |id| id == ROUND),
            false => drop(stand_out(&mut input, ROUND)),
        }
        let here = without_away(&outline, &input);
        assert!(!here.between.contains(&Uuid::from_u128(ROUND)));
        assert!(here.chapters == outline.chapters);
    }
}
