//! What must not be printed, and what must not be printed twice.

use super::*;

pub(super) fn judged(sample: &mut Sample, number: usize, mark: f32, kind: Kind) {
    sample.change(number, |known| {
        known.mark = Some(Judgement::new(mark, kind));
    });
}

pub(super) fn words(sample: &mut Sample, number: usize, words: &str) {
    sample.input.photos[number].words = words.split(' ').map(str::to_owned).collect();
}

/// All a plan names, by their numbers.
pub(super) fn named(plan: &PlannedPages) -> Vec<usize> {
    let spare = plan.chapters.iter().flat_map(|c| &c.spare);
    let named = numbers(standing(plan).iter().chain(spare)).into_iter();
    named.map(|id| id as usize - 1).collect()
}

fn on_large(plan: &PlannedPages) -> Vec<usize> {
    let openers = plan.chapters.iter().filter_map(|c| c.opener);
    let large = openers.chain(plan.cover).chain(plan.numbers);
    large.map(|id| id.as_u128() as usize - 1).collect()
}

#[test]
fn what_is_unsuitable_is_nowhere_whatever_its_mark() {
    let mut sample = sample(ReviewKind::Family);
    let mut days = row(date(3, 1), 6, Away, 5);
    days[2].2 = 1;
    sample.chapter(Journey, &days);
    let unfit = [2, 7, 10, 20];
    for number in unfit {
        judged(&mut sample, number, 9.0, Kind::Unsuitable);
        sample.change(number, |known| known.offer.persons = vec![EMMA]);
    }
    sample.order.persons = vec![EMMA];
    let plan = plan(&sample);
    check(&sample, &plan);
    let named = named(&plan);
    assert!(named.len() > 15 && unfit.iter().all(|n| !named.contains(n)));
}

/// The best of all, and the only ones with somebody whom the user chose: they would be the
/// cover.
#[test]
fn what_shows_the_same_as_an_unsuitable_or_a_refused_one_goes_with_it() {
    let sofa = "Sofa Decke Kissen Lampe";
    for (minutes, alike, same_words, stays) in [
        (1, true, false, false),
        (10, true, false, false),
        (12, true, false, true),
        (12, false, true, false),
        (16, false, true, true),
        (1, false, false, true),
    ] {
        for refused in [false, true] {
            let mut sample = pair(minutes, sofa, if same_words { sofa } else { "Kind" });
            sample.order.persons = vec![EMMA];
            sample.change(6, |known| {
                known.mark = (!refused).then(|| Judgement::new(9.0, Kind::Unsuitable));
                known.refused = refused;
            });
            let print = sample.known[6].measured.print;
            sample.change(7, |known| {
                known.mark = Some(Judgement::new(9.0, Kind::Landscape));
                known.offer.persons = vec![EMMA];
                if alike {
                    known.measured.print = print ^ 1;
                }
            });
            let plan = plan(&sample);
            let named = named(&plan);
            let case = format!("{minutes} {alike} {same_words} {refused}");
            assert!(!named.contains(&6), "{case}");
            assert_eq!(named.contains(&7), stays, "{case}");
            assert_eq!(on_large(&plan).contains(&7), stays, "{case}");
        }
    }
}

#[test]
fn a_hopeless_photo_is_not_printed_even_for_its_day() {
    for (mark, is_there) in [(1.0, false), (2.99, false), (3.0, true)] {
        let mut sample = sample(ReviewKind::Family);
        let mut days = row(date(3, 1), 4, Away, 5);
        days[2].2 = 1;
        sample.chapter(Journey, &days);
        judged(&mut sample, 10, mark, Kind::People);
        let plan = plan(&sample);
        check(&sample, &plan);
        assert_eq!(named(&plan).contains(&10), is_there, "{mark}");
    }
    // Then a chapter may be without any.
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(Journey, &row(date(3, 1), 1, Away, 3));
    (0..3).for_each(|number| judged(&mut sample, number, 1.0, Kind::People));
    let plan = plan(&sample);
    assert!(named(&plan).is_empty() && plan.chapters[0].pages.is_empty());
}

#[test]
fn hopeless_photos_make_no_pages() {
    let mut sample = sample(ReviewKind::Outdoor);
    for month in [2, 5] {
        sample.chapter(Journey, &row(date(month, 1), 5, Mountains, 20));
    }
    let before = plan(&sample).chapters[1].pages.len();
    for number in 103..200 {
        judged(&mut sample, number, 2.0, Kind::Landscape);
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages = plan.chapters[1].pages.len();
    assert!(before > 8 && (1..=2).contains(&pages), "{pages}, {before}");
}

#[test]
fn without_a_model_the_most_blurred_are_not_printed() {
    let mut sample = sample(ReviewKind::Family);
    // Three of 60, two of them alone on their days.
    let mut days = row(date(3, 1), 12, Away, 5);
    (days[3].2, days[7].2, days[9].2) = (1, 1, 8);
    days[10].2 = 10;
    sample.chapter(Journey, &days);
    assert_eq!(sample.known.len(), 60);
    let blurred = [15, 31, 40];
    for number in 0..60 {
        sample.change(number, |known| {
            known.mark = None;
            known.measured.sharpness = match blurred.contains(&number) {
                true => 1.0,
                false => 100.0 + number as f32,
            };
        });
    }
    let named = named(&plan(&sample));
    assert!(named.len() > 20 && blurred.iter().all(|n| !named.contains(n)));
    // One the model gave no mark is not measured against the others.
    for number in 0..60 {
        if number != 15 {
            judged(&mut sample, number, 6.0, Kind::People);
        }
    }
    let plan = plan_of(&sample);
    assert!(standing(&plan).contains(&sample.known[15].offer.id));
}

/// Another camera may be softer as a whole.
#[test]
fn without_a_model_no_chapter_goes_because_of_its_camera() {
    let mut sample = sample(ReviewKind::Family);
    for (month, days) in [(2, 1), (5, 20)] {
        sample.chapter(Journey, &row(date(month, 1), days, Away, 10));
    }
    for number in 0..210 {
        sample.change(number, |known| {
            known.mark = None;
            known.measured.sharpness = if number < 10 { 1.0 } else { 100.0 } + number as f32;
        });
    }
    let named = named(&plan(&sample));
    assert!(named.iter().filter(|n| **n < 10).count() >= 4);
    // Of the others ten are left out.
    assert!(!named.iter().any(|n| (10..20).contains(n)));
}

/// Two photos so many minutes apart, among those of other days, with these words.
fn pair(minutes: i64, a: &str, b: &str) -> Sample {
    let mut sample = sample(ReviewKind::Family);
    let mut days = row(date(3, 1), 4, Away, 6);
    days[1].2 = 2;
    sample.chapter(Journey, &days);
    let began = sample.known[6].offer.taken;
    sample.change(7, |known| known.offer.taken.0 = began.0 + minutes * 60_000);
    words(&mut sample, 6, a);
    words(&mut sample, 7, b);
    sample
}

#[test]
fn photos_of_one_quarter_of_an_hour_with_the_same_words_are_one_series() {
    let dome = "Kuppel Kirche Himmel Turm";
    let both = |sample: Sample| {
        let named = named(&plan(&sample));
        assert!(named.contains(&6) || named.contains(&7));
        named.contains(&6) && named.contains(&7)
    };
    assert!(!both(pair(15, dome, dome)));
    assert!(both(pair(16, dome, dome)));
    // Three of five are the same, whatever their order and their case; then three of six.
    assert!(!both(pair(5, dome, "turm Himmel Kuppel Baum")));
    assert!(both(pair(5, dome, "Turm Himmel Kuppel Baum Auto")));
    // Nobody looked at them, or hardly.
    assert!(both(pair(5, "", "")));
    assert!(both(pair(5, "Himmel Berg", "Himmel Berg")));
    // Only the day is known.
    let mut sample = pair(0, dome, dome);
    for number in [6, 7] {
        sample.change(number, |known| known.offer.taken = at(date(3, 2), 0));
    }
    assert!(both(sample));
}

#[test]
fn a_chapter_without_others_has_a_second_one_of_a_series_but_not_beside_the_first() {
    for (kind, stand) in [(Journey, 2), (month(3), 1)] {
        for photos in [2, 5] {
            let mut sample = sample(ReviewKind::Family);
            sample.chapter(kind, &row(date(3, 1), 1, Away, photos));
            sample.chapter(Journey, &row(date(6, 1), 4, Away, 6));
            for number in 0..photos {
                words(&mut sample, number, "Kind Schnee Schlitten Winter");
                let began = at(date(3, 1), 600).0;
                sample.change(number, |known| {
                    known.offer.taken.0 = began + 2 * 60_000 * number as i64;
                });
            }
            let plan = plan(&sample);
            let chapter = &plan.chapters[0];
            assert_eq!(chapter.opener.is_some(), stand == 2);
            assert_eq!(on_pages(chapter).len(), 1, "{photos}");
            let named = named(&plan).into_iter().filter(|n| *n < photos);
            assert_eq!(named.count(), stand);
        }
    }
}

#[test]
fn what_shows_a_page_a_sign_or_a_map_is_never_large() {
    for shown in [
        "Felswand Berg Beschriftung Himmel",
        "Berg Wegweiser Himmel",
        "Berg Wanderkarte Hand",
        "Turm Beschriftung",
        "Kind Buchseite",
        "Mann Zeitung",
        "Berg Infotafel",
    ] {
        let mut sample = sample(ReviewKind::Outdoor);
        sample.chapter(Journey, &row(date(3, 1), 3, Mountains, 8));
        sample.chapter(Journey, &row(date(6, 1), 3, Mountains, 8));
        for number in 0..48 {
            // By far the best, and nearly all of the first chapter.
            if number < 22 || number % 3 == 0 {
                judged(&mut sample, number, 9.0, Kind::Landscape);
                words(&mut sample, number, shown);
            } else {
                judged(&mut sample, number, 4.5, Kind::Landscape);
            }
        }
        let plan = plan(&sample);
        let large = on_large(&plan);
        assert_eq!(large.len(), 4, "{shown}");
        assert!(large.iter().all(|n| *n >= 22 && n % 3 != 0), "{large:?}");
        // On the pages it may stand.
        assert!(named(&plan).iter().any(|n| *n < 22));
    }
    // Without another one the chapter begins without a photo.
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(3, 1), 2, Mountains, 4));
    (0..8).for_each(|number| words(&mut sample, number, "Berg Schild"));
    let plan = plan(&sample);
    assert!(on_large(&plan).is_empty() && !plan.chapters[0].pages.is_empty());
}

/// The opener, the cover and the photo beside the numbers count as well.
#[test]
fn what_is_large_is_not_on_a_page_once_more() {
    let mut sample = sample(ReviewKind::Family);
    sample.order.kind = ReviewKind::Mixed;
    for month in [3, 6] {
        sample.chapter(Journey, &row(date(month, 1), 5, Away, 8));
    }
    // Four of each day within a few minutes, by far the best ones.
    for number in 0..80 {
        let first = number / 8 * 8;
        if number - first < 4 {
            let began = sample.known[first].offer.taken.0;
            judged(&mut sample, number, 9.0, Kind::People);
            words(&mut sample, number, "Kind Mütze Schnee Winter");
            sample.change(number, |known| {
                known.offer.taken.0 = began + 4 * 60_000 * (number - first) as i64;
            });
        }
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let large = on_large(&plan);
    assert!(
        large.len() == 4 && large.iter().all(|n| n % 8 < 4),
        "{large:?}"
    );
    let mut seen = HashSet::new();
    let named = named(&plan).into_iter().filter(|n| n % 8 < 4);
    assert!(named.map(|n| n / 8).all(|day| seen.insert(day)));
}

#[test]
fn hopeless_photos_give_a_chapter_no_claim() {
    let mut sample = Sample::new(ReviewKind::Outdoor, Extent::Short);
    for month in [2, 4, 6] {
        sample.chapter(Journey, &row(date(month, 1), 5, Mountains, 6));
    }
    sample.chapter(Journey, &row(date(8, 1), 5, Mountains, 30));
    // Of each day of the last one six are left as well.
    for number in 90..240 {
        if number % 30 >= 6 {
            judged(&mut sample, number, 1.0, Kind::Landscape);
        }
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages = plan.chapters.iter().map(|c| c.pages.len());
    let pages: Vec<usize> = pages.collect();
    assert!(pages[3] <= pages[0] + 1, "{pages:?}");
}

#[test]
fn two_of_a_series_without_an_opener_are_not_beside_each_other() {
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(Journey, &row(date(3, 1), 1, Away, 2));
    let began = sample.known[0].offer.taken.0;
    sample.change(1, |known| known.offer.taken.0 = began + 60_000);
    // Nothing for a large field.
    (0..2).for_each(|number| words(&mut sample, number, "Turm Wegweiser Himmel"));
    let plan = plan(&sample);
    assert_eq!(plan.chapters[0].opener, None);
    assert_eq!(standing(&plan).len(), 1);
}

#[test]
fn the_cover_leaves_a_chapter_the_only_photo_it_can_begin_with() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(3, 1), 2, Mountains, 4));
    (0..7).for_each(|number| words(&mut sample, number, "Berg Schild"));
    let plan = plan(&sample);
    let only = Some(sample.known[7].offer.id);
    assert_eq!((plan.cover, plan.chapters[0].opener), (None, only));
}
