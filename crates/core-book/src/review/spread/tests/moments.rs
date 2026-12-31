//! Photos of one minute are one series, whatever a model or their pictures say of them.

use super::unfit::{judged, named, words};
use super::*;

/// The second photo of a day so many seconds after its first, in a chapter with others.
fn pair(seconds: i64, a: &str, b: &str) -> Sample {
    let mut sample = sample(ReviewKind::Family);
    let mut days = row(date(3, 1), 4, Away, 6);
    days[1].2 = 2;
    sample.chapter(Journey, &days);
    after(&mut sample, 7, 6, seconds);
    words(&mut sample, 6, a);
    words(&mut sample, 7, b);
    sample
}

/// Takes a photo so many seconds after another one.
fn after(sample: &mut Sample, number: usize, first: usize, seconds: i64) {
    let began = sample.known[first].offer.taken.0;
    sample.change(number, |known| known.offer.taken.0 = began + seconds * 1000);
}

/// Which of the two of [`pair`] are named anywhere, also to change for.
fn left(sample: &Sample) -> Vec<usize> {
    let plan = plan(sample);
    check(sample, &plan);
    let mut named = named(&plan);
    named.retain(|number| [6, 7].contains(number));
    named.sort_unstable();
    named
}

const SEA: &str = "Meer Strand Welle Himmel";
const CHILD: &str = "Kind Eimer Sand Hut";

#[test]
fn two_of_one_minute_are_one_whatever_their_words_say() {
    for seconds in [0, 48, 60, -48] {
        assert_eq!(left(&pair(seconds, SEA, CHILD)).len(), 1, "{seconds}");
    }
    for seconds in [61, -61] {
        assert_eq!(left(&pair(seconds, SEA, CHILD)), [6, 7], "{seconds}");
    }
    // Nobody has looked at one of them, or at both.
    for (a, b) in [("", CHILD), (SEA, ""), ("", "")] {
        assert_eq!(left(&pair(48, a, b)).len(), 1);
        assert_eq!(left(&pair(61, a, b)), [6, 7]);
    }
}

#[test]
fn of_one_minute_the_better_one_is_printed() {
    for better in [6, 7] {
        let mut sample = pair(48, SEA, CHILD);
        judged(&mut sample, 13 - better, 5.0, Kind::Landscape);
        judged(&mut sample, better, 8.0, Kind::Landscape);
        assert_eq!(left(&sample), [better]);
    }
}

/// Midnight stands for a day without a time.
#[test]
fn a_photo_without_a_time_is_of_no_minute() {
    let midnight = at(date(3, 2), 0);
    let mut sample = pair(48, SEA, CHILD);
    for number in [6, 7] {
        sample.change(number, |known| known.offer.taken = midnight);
    }
    assert_eq!(left(&sample), [6, 7]);
    // Nor if the other one has one just after it.
    sample.change(7, |known| known.offer.taken.0 = midnight.0 + 30_000);
    assert_eq!(left(&sample), [6, 7]);
}

/// Each is compared with one that is printed, not with its neighbour.
#[test]
fn a_photo_every_50_seconds_does_not_shrink_to_one() {
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(Journey, &row(date(3, 1), 1, Away, 13));
    sample.chapter(Journey, &row(date(6, 1), 4, Away, 6));
    (1..13).for_each(|number| after(&mut sample, number, 0, 50 * number as i64));
    // All that is on the spot, not only five of three minutes.
    let ids = |chapter: usize| -> Vec<Uuid> {
        let days = sample.outline.chapters[chapter].days.iter();
        days.flat_map(|day| day.photos.clone()).collect()
    };
    let lists = [ids(0), ids(1)];
    let Sample {
        input,
        outline,
        order,
        known,
    } = &sample;
    let plan = spread(known, &lists, input, outline, &Named::default(), order);
    let mut of_it = named(&plan);
    of_it.retain(|number| *number < 13);
    of_it.sort_unstable();
    // Of three in a row one at least, of two next to each other never both.
    assert!((5..=7).contains(&of_it.len()), "{of_it:?}");
    assert!(
        of_it
            .windows(2)
            .all(|two| (2..=3).contains(&(two[1] - two[0])))
    );
}

#[test]
fn what_is_large_has_no_other_of_its_minute_anywhere() {
    let mut sample = sample(ReviewKind::Mixed);
    for month in [3, 6] {
        sample.chapter(Journey, &row(date(month, 1), 5, Away, 8));
    }
    // By far the best of each day are pairs of one minute.
    for number in (0..80).filter(|number| number % 8 < 2) {
        judged(&mut sample, number, 9.0, Kind::Landscape);
        after(
            &mut sample,
            number,
            number / 8 * 8,
            40 * (number % 8) as i64,
        );
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!(plan.cover.is_some() && plan.numbers.is_some());
    let mut seen = HashSet::new();
    let pairs = named(&plan).into_iter().filter(|number| number % 8 < 2);
    let days: Vec<usize> = pairs.map(|number| number / 8).collect();
    assert_eq!(days.len(), 10);
    assert!(days.into_iter().all(|day| seen.insert(day)));
}

#[test]
fn a_chapter_of_one_minute_begins_with_its_best_photo_and_has_no_page() {
    for (kind, opener) in [(Journey, true), (month(3), false)] {
        for same in [SEA, ""] {
            let mut sample = sample(ReviewKind::Family);
            sample.chapter(kind, &row(date(3, 1), 1, Away, 4));
            sample.chapter(Journey, &row(date(6, 1), 4, Away, 6));
            for number in 0..4 {
                after(&mut sample, number, 0, 15 * number as i64);
                words(&mut sample, number, same);
            }
            judged(&mut sample, 2, 9.0, Kind::Landscape);
            let plan = plan(&sample);
            let chapter = &plan.chapters[0];
            assert_eq!(chapter.opener.is_some(), opener);
            assert_eq!(chapter.pages.len(), usize::from(!opener));
            let of_it = named(&plan).into_iter().filter(|number| *number < 4);
            assert_eq!(of_it.collect::<Vec<_>>(), [2]);
        }
    }
}

/// A sign cannot be the opener: rather that is left out than the other one.
#[test]
fn a_chapter_does_not_lose_its_opener_for_a_better_sign() {
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(Journey, &row(date(3, 1), 1, Away, 2));
    sample.chapter(Journey, &row(date(6, 1), 4, Away, 6));
    after(&mut sample, 1, 0, 30);
    words(&mut sample, 0, "Turm Wegweiser Himmel");
    judged(&mut sample, 0, 9.0, Kind::Landscape);
    judged(&mut sample, 1, 5.0, Kind::Landscape);
    let plan = plan(&sample);
    assert_eq!(plan.chapters[0].opener, Some(sample.known[1].offer.id));
    assert!(plan.chapters[0].pages.is_empty());
}

/// Two people took them, and one of them was on a tour.
#[test]
fn a_chapter_is_not_missing_because_another_has_its_minute() {
    let mut sample = sample(ReviewKind::Mixed);
    sample.chapter(Journey, &row(date(3, 1), 1, Mountains, 6));
    sample.chapter(month(3), &row(date(3, 1), 1, Home, 2));
    for number in 0..6 {
        judged(&mut sample, number, 9.0, Kind::Landscape);
    }
    after(&mut sample, 6, 0, 20);
    after(&mut sample, 7, 1, 20);
    judged(&mut sample, 7, 8.0, Kind::Landscape);
    let plan = plan(&sample);
    assert_eq!(on_pages(&plan.chapters[1]), [sample.known[7].offer.id]);
}
