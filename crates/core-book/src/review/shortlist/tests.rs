use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::super::testing::*;
use super::super::{ChapterKind, DayKind, Extent, ReviewKind};
use super::*;
use crate::describe::Shows;
use ChapterKind::{Group, Journey};
use DayKind::{Away, Mountains};

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);

fn sample() -> Sample {
    Sample::new(ReviewKind::Outdoor, Extent::Normal)
}

/// The numbers of the photos of a day, from 0 on, among those of the sample.
fn of_day(sample: &Sample, list: &[Uuid], chapter: usize, day: usize) -> usize {
    let photos = &sample.outline.chapters[chapter].days[day].photos;
    list.iter().filter(|id| photos.contains(id)).count()
}

#[test]
fn there_are_at_most_400_in_all_and_25_for_a_page() {
    let mut rich = sample();
    for month in 1..=6 {
        rich.chapter(Journey, &row(date(month, 3), 6, Mountains, 40));
    }
    let lists = rich.lists();
    assert_eq!(lists.iter().map(Vec::len).sum::<usize>(), 400);
    // All chapters are the same.
    assert!(lists.iter().all(|list| (65..=68).contains(&list.len())));

    // A single page is wished for where there are but a few photos.
    let mut one = sample();
    let few = one.chapter(Group, &row(date(2, 1), 1, Mountains, 40));
    // One burst: about the same moment is as good as one photo.
    for number in 0..40 {
        one.change(number, |known| {
            known.offer.taken = at(date(2, 1), 600);
        });
    }
    assert!(one.lists()[few].len() <= 25);
}

#[test]
fn each_photo_is_listed_once_and_only_of_ticked_days() {
    let mut sample = sample();
    let first = sample.chapter(Journey, &row(date(3, 1), 4, Mountains, 10));
    let second = sample.chapter(Group, &row(date(5, 1), 3, Mountains, 10));
    let third = sample.chapter(Group, &row(date(7, 1), 3, Mountains, 10));
    sample.outline.chapters[first].days[1].ticked = false;
    sample.outline.chapters[second].ticked = false;
    let lists = sample.lists();
    assert_eq!(lists.len(), 3);
    assert_eq!(of_day(&sample, &lists[first], first, 1), 0);
    assert_eq!((lists[first].len(), lists[third].len()), (30, 30));
    assert!(lists[second].is_empty());
    let all: HashSet<&Uuid> = lists.iter().flatten().collect();
    assert_eq!(all.len(), 60);
}

#[test]
fn every_day_is_listed_before_a_day_with_hundreds_takes_all() {
    let mut sample = sample();
    let mut days = row(date(3, 1), 12, Mountains, 2);
    days[4].2 = 300;
    let chapter = sample.chapter(Journey, &days);
    let list = &sample.lists()[chapter];
    let listed = |day| of_day(&sample, list, chapter, day);
    assert!((0..12).all(|day| listed(day) == 2.min(days[day].2) || day == 4));
    assert!(listed(4) > 20);
    // The best first: each day once.
    assert!((0..12).all(|day| of_day(&sample, &list[..12], chapter, day) == 1));
}

#[test]
fn who_was_chosen_goes_first() {
    let mut sample = sample();
    let chapter = sample.chapter(Journey, &row(date(3, 1), 1, Mountains, 600));
    for number in 0..600 {
        let who = if number % 10 == 0 { EMMA } else { OMA };
        sample.change(number, |known| known.offer.persons = vec![who]);
    }
    sample.order.persons = vec![EMMA];
    let list = &sample.lists()[chapter];
    let emmas = |list: &[Uuid]| {
        list.iter()
            .filter(|id| (id.as_u128() - 1) % 10 == 0)
            .count()
    };
    assert_eq!((list.len(), emmas(list)), (400, 60));
    assert!(emmas(&list[..10]) >= 7);
}

#[test]
fn people_and_views_are_both_listed() {
    let mut sample = sample();
    let chapter = sample.chapter(Journey, &row(date(3, 1), 1, Mountains, 600));
    for number in 20..600 {
        sample.change(number, |known| known.offer.people = 2);
    }
    let list = &sample.lists()[chapter];
    let views = list.iter().filter(|id| id.as_u128() <= 20).count();
    assert_eq!((list.len(), views), (400, 20));
}

#[test]
fn of_a_burst_only_a_few_are_listed() {
    let mut sample = sample();
    let chapter = sample.chapter(Journey, &row(date(3, 1), 1, Mountains, 60));
    for number in 0..30 {
        sample.change(number, |known| {
            known.offer.taken = crate::LocalTime(at(date(3, 1), 420).0 + number as i64 * 1000);
        });
    }
    let list = &sample.lists()[chapter];
    let burst = list.iter().filter(|id| id.as_u128() <= 30).count();
    assert_eq!((burst, list.len()), (5, 35));
}

#[test]
fn maps_and_signs_are_left_out_even_if_there_is_nothing_else() {
    let mut sample = sample();
    let mixed = sample.chapter(Group, &row(date(3, 1), 1, Mountains, 4));
    let only = sample.chapter(Group, &row(date(4, 1), 1, Mountains, 2));
    for (number, word) in [
        (0, "Landkarte"),
        (1, "Kassenbon"),
        (4, "Wegweiser"),
        (5, "Dokument"),
    ] {
        sample.input.photos[number].words = vec![word.into()];
        sample.change(number, |known| known.offer.shows = Some(Shows::Detail));
    }
    let lists = sample.lists();
    assert_eq!(numbers(&lists[mixed]), [3, 4]);
    assert!(lists[only].is_empty());
}

#[test]
fn the_order_of_the_photos_does_not_matter() {
    let mut sample = sample();
    for month in [2, 4, 6] {
        sample.chapter(Journey, &row(date(month, 1), 5, Away, 60));
    }
    // Many at the same time.
    for number in 0..sample.known.len() {
        sample.change(number, |known| {
            known.offer.taken = at(known.offer.taken.date(), 0)
        });
    }
    let lists = sample.lists();
    sample.input.photos.reverse();
    sample.input.photos.rotate_left(77);
    for day in &mut sample.outline.chapters[1].days {
        day.photos.reverse();
    }
    assert_eq!(sample.lists(), lists);
}

#[test]
fn nothing_gives_nothing() {
    assert!(sample().lists().is_empty());
    let mut sample = sample();
    sample.chapter(Group, &row(date(3, 1), 2, Mountains, 0));
    // Ids nobody has a photo for.
    sample.outline.chapters[0].days[0].photos = vec![Uuid::from_u128(77)];
    assert_eq!(sample.lists(), [Vec::<Uuid>::new()]);
}

#[test]
fn forty_thousand_photos_take_little_time() {
    let mut sample = sample();
    for month in 1..=10 {
        sample.chapter(Journey, &row(date(month, 1), 20, Away, 200));
    }
    for number in 0..sample.known.len() {
        sample.input.photos[number].offer.taken.0 =
            sample.known[number].offer.taken.date().ordinal() as i64 * 86_400_000
                + 1_900_000_000_000
                + number as i64 % 200 * 240_000;
    }
    assert_eq!(sample.input.photos.len(), 40_000);
    let begun = Instant::now();
    assert_eq!(sample.lists().len(), 10);
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn how_many_pages_there_will_be_is_known_before_anybody_looks_at_a_photo() {
    let mut whole = sample();
    let journey = whole.chapter(Journey, &row(date(3, 1), 6, Mountains, 12));
    whole.chapter(Group, &row(date(5, 1), 6, Mountains, 12));
    let expected = |sample: &Sample| expected_pages(&sample.input, &sample.outline, &sample.order);
    // Cover, numbers, map and end, and an opener for each chapter.
    let planned = |sample: &Sample| {
        let plan = sample.planned(&crate::review::Named::default());
        let ticked = sample.outline.chapters.iter().filter(|c| c.ticked).count();
        let pages = plan.chapters.iter().map(|chapter| chapter.pages.len());
        4 + ticked + pages.sum::<usize>()
    };
    assert!(expected(&whole).abs_diff(planned(&whole)) <= 2);
    whole.outline.chapters[journey].ticked = false;
    let one = expected(&whole);
    assert!(one.abs_diff(planned(&whole)) <= 2, "{one}");
    // A chapter none of whose photos is of use still has its page.
    let mut bare = sample();
    bare.chapter(Journey, &row(date(3, 1), 3, Mountains, 0));
    assert_eq!(expected(&bare), 5);
}
