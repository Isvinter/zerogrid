use time::Date;
use uuid::Uuid;

use super::*;
use crate::review::edit::testing::*;
use crate::review::home::{home, is_unsure};
use crate::review::testing::{date, dates, outlined, titles_of};
use crate::review::{
    At, DayKind, Named, NoGround, OutlineEdit, PhotoFrom, ReviewKind, closing, map_page, numbers,
    unrecorded_days,
};

mod away;
mod elsewhere;
mod photos;

fn left_out(input: &ReviewInput, kind: ReviewKind, all: &[At]) -> Outline {
    let mut outline = outlined(input, kind);
    for at in all {
        change(&mut outline, input, OutlineEdit::LeaveOut(*at));
    }
    outline
}

fn between(id: u128) -> At {
    At::Between(Uuid::from_u128(id))
}

/// No photo is of a recording that is not there.
#[track_caller]
fn fits(input: &ReviewInput) {
    for photo in &input.photos {
        let there = match photo.from {
            PhotoFrom::Tour(id) => input.tours.iter().any(|tour| tour.id == id),
            PhotoFrom::Flight(id) => input.flights.iter().any(|f| f.values.id == id),
            PhotoFrom::LeftOut | PhotoFrom::None => true,
        };
        assert!(there);
    }
}

#[test]
fn with_nothing_left_out_it_is_the_same() {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Mixed);
    assert!(taken(&input, &outline) == input);
    assert!(still_there(&outline, &input) == outline);
}

#[test]
fn what_is_left_out_counts_nowhere() {
    let input = varied();
    let before = outlined(&input, ReviewKind::Outdoor);
    let ride = At::Day {
        chapter: before.chapters[3].id,
        date: date(8, 4),
    };
    let ski = day_of(&before, 0, 0);
    let all = [
        ride,
        ski,
        between(LONG),
        between(FLIGHT),
        between(4),
        At::Loose(date(5, 25)),
    ];
    let outline = left_out(&input, ReviewKind::Outdoor, &all);
    let taken = taken(&input, &outline);
    fits(&taken);
    assert_eq!(taken.tours.len(), input.tours.len() - 3);
    assert!(taken.flights.is_empty());
    // Five of the ride, six on ski, two of the long tour and three of the camp.
    assert_eq!(taken.photos.len(), input.photos.len() - 16);
    let [then, now] = [(&input, &before), (&taken, &outline)].map(|(input, outline)| {
        (
            unrecorded_days(outline, input),
            numbers(input, outline).unrecorded,
        )
    });
    let gone: Vec<Date> = then.0.difference(&now.0).copied().collect();
    assert_eq!(gone, [date(2, 5), date(5, 25)]);
    assert_ne!(then.1, now.1);
    let dir = tempfile::tempdir().unwrap();
    let map = |input, outline: &Outline| {
        let named = Named::default();
        let made = map_page(
            ReviewKind::Outdoor,
            input,
            outline,
            &named,
            &NoGround,
            dir.path(),
        );
        made.unwrap().unwrap()
    };
    let legend = |page: crate::review::MapPage| {
        let rows = page.legend.unwrap().1.into_iter();
        rows.map(|(name, _)| name).collect::<Vec<_>>()
    };
    let (then, now) = (map(&input, &before), map(&taken, &outline));
    assert!(legend(then).contains(&"Fliegen".to_owned()));
    let now = legend(now);
    assert!(!now.contains(&"Fliegen".to_owned()) && !now.contains(&"Longboard".to_owned()));
}

#[test]
fn home_stays_where_it_is() {
    let mut input = varied();
    // All that tells of home is left out but one place far away.
    input
        .photos
        .retain(|photo| photo.offer.id.as_u128() < 900_000);
    let mut outline = outlined(&input, ReviewKind::Mixed);
    let before = (home(&input), is_unsure(&input));
    assert!(before.0.is_some());
    while let Some(id) = outline.between.first() {
        let edit = OutlineEdit::LeaveOut(At::Between(*id));
        change(&mut outline, &input, edit);
    }
    while let Some(chapter) = outline.chapters.first() {
        let edit = OutlineEdit::LeaveOutChapter {
            chapter: chapter.id,
        };
        change(&mut outline, &input, edit);
    }
    let taken = taken(&input, &outline);
    fits(&taken);
    assert!(taken.tours.is_empty() && !taken.around.is_empty());
    assert!((home(&taken), is_unsure(&taken)) == before);
    let without = ReviewInput {
        around: Vec::new(),
        ..taken
    };
    assert!(home(&without) != before.0);
}

#[test]
fn a_photo_of_a_month_stays_without_its_tour() {
    let input = varied();
    let outline = left_out(&input, ReviewKind::Mixed, &[between(LONG)]);
    let taken = taken(&input, &outline);
    fits(&taken);
    let photo = |id: u128| {
        let mut photos = taken.photos.iter();
        photos.find(|photo| photo.offer.id.as_u128() == id)
    };
    assert_eq!(photo(71_010).unwrap().from, PhotoFrom::LeftOut);
    assert!(photo(71_000).is_none());
}

#[test]
fn a_photo_that_came_later_goes_with_its_tour() {
    let mut input = varied();
    let outline = left_out(&input, ReviewKind::Outdoor, &[between(ROUND)]);
    let mut late = input.photos.clone();
    late.retain(|photo| photo.offer.id.as_u128() == 72_000);
    late[0].offer.id = Uuid::from_u128(1);
    input.photos.extend(late);
    let taken = taken(&input, &outline);
    fits(&taken);
    assert!(taken.photos.iter().all(|p| p.offer.id.as_u128() != 1));
}

#[test]
fn how_many_are_not_labelled_is_of_what_is_there() {
    let mut input = varied();
    for photo in &mut input.photos {
        photo.offer.shows = None;
    }
    input.unlabelled = input.photos.len();
    let outline = left_out(&input, ReviewKind::Outdoor, &[between(ROUND)]);
    let taken = taken(&input, &outline);
    assert_eq!(taken.unlabelled, taken.photos.len());
}

#[test]
fn a_day_of_which_nothing_is_there_is_not_printed() {
    let input = varied();
    let before = outlined(&input, ReviewKind::Outdoor);
    // The first day has the tour, the next one nothing but that.
    let first = day_of(&before, 2, 0);
    let outline = left_out(&input, ReviewKind::Outdoor, &[first]);
    assert_eq!(outline.chapters[2].days.len(), 2);
    let printed = still_there(&outline, &taken(&input, &outline));
    assert_eq!(dates(&printed.chapters[2]), [date(6, 14)]);

    // Neither one whose tour was deleted since.
    let mut without = input.clone();
    without.tours.retain(|tour| tour.id.as_u128() != 3);
    let printed = still_there(&before, &without);
    assert_eq!(dates(&printed.chapters[3]), [date(8, 3), date(8, 4)]);
    assert_eq!(titles_of(&printed), titles_of(&before));
}

#[test]
fn without_a_tick_what_is_in_between_has_no_bars_but_counts() {
    let input = varied();
    let mut outline = outlined(&input, ReviewKind::Outdoor);
    let numbers_before = numbers(&input, &outline);
    let before = closing(&input, &outline, &Named::default());
    assert!(before.between.is_some());
    outline.between_ticked = false;
    let after = closing(&input, &outline, &Named::default());
    assert!(after.between.is_none());
    assert!((after.most, after.others) == (before.most, before.others));
    assert!(numbers(&input, &outline) == numbers_before);
}

#[test]
fn a_day_is_not_unrecorded_because_its_tour_was_left_out() {
    let mut input = varied();
    // What is on the photos of the last day would make it a day outdoors.
    for photo in &mut input.photos {
        if photo.from == PhotoFrom::Tour(Uuid::from_u128(JOURNEY)) {
            photo.words = vec!["Berg".into()];
        }
    }
    let before = outlined(&input, ReviewKind::Outdoor);
    let first = day_of(&before, 2, 0);
    let outline = left_out(&input, ReviewKind::Outdoor, &[first]);
    let without = taken(&input, &outline);
    fits(&without);
    let of_last = without.photos.iter();
    let of_last = of_last.filter(|photo| photo.offer.taken.date() == date(6, 14));
    assert_eq!(of_last.count(), 3);
    assert_eq!(
        unrecorded_days(&outline, &without),
        unrecorded_days(&before, &input)
    );

    // Neither one that is called something else than its photos are.
    let mut outline = before.clone();
    let last = &mut outline.chapters[2].days[2];
    last.what = DayKind::Mountains;
    let all = unrecorded_days(&outline, &input);
    let first = OutlineEdit::LeaveOut(first);
    change(&mut outline, &input, first);
    assert_eq!(unrecorded_days(&outline, &taken(&input, &outline)), all);
}
