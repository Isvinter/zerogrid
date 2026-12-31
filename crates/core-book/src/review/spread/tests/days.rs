//! No day is left out as long as there is room, and in a mixed book neither side takes
//! more than its part.

use super::*;

fn chance(seed: u64, of: u64) -> usize {
    (mixed(seed) % of) as usize
}

fn mark(sample: &mut Sample, number: usize, mark: f32) {
    sample.change(number, |known| {
        known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
    });
}

/// How many days have photos, but none in the book.
fn missing(sample: &Sample, plan: &PlannedPages) -> usize {
    let standing: HashSet<Uuid> = standing(plan).into_iter().collect();
    let days = sample.outline.chapters.iter().flat_map(|c| &c.days);
    let days = days.filter(|day| !day.photos.is_empty());
    days.filter(|day| !day.photos.iter().any(|photo| standing.contains(photo)))
        .count()
}

#[test]
fn days_with_only_weak_photos_stay_while_there_is_room() {
    for (days, of_day, weak) in [(10, 1, 8), (10, 3, 8), (12, 5, 9), (14, 4, 7), (6, 2, 6)] {
        let mut sample = sample(ReviewKind::Outdoor);
        sample.chapter(Journey, &row(date(3, 1), days, Mountains, of_day));
        sample.chapter(Group, &row(date(6, 1), 4, Mountains, 8));
        for number in 0..days as usize * of_day {
            let grade = if number / of_day < weak { 3.5 } else { 6.0 };
            mark(&mut sample, number, grade);
        }
        let plan = plan(&sample);
        check(&sample, &plan);
        assert_eq!(missing(&sample, &plan), 0, "{days} days");
    }
}

#[test]
fn a_long_journey_may_have_more_than_a_third_rather_than_lose_days() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(3, 1), 55, Mountains, 1));
    for month in [7, 9] {
        sample.chapter(Group, &row(date(month, 1), 3, Mountains, 1));
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    assert_eq!(missing(&sample, &plan), 0);
}

/// Journeys with few photos a day, many of them weak.
#[test]
fn no_day_is_missing_in_a_short_book() {
    let mut short = 0;
    for seed in 0..150 {
        let kind = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed][chance(seed, 3)];
        let mut sample = sample(kind);
        for chapter in 0..(1 + chance(seed + 3, 6)) as u64 {
            let days = 1 + chance(seed * 17 + chapter, 10) as i64;
            let mut days = row(date(chapter as u8 + 1, 1), days, Mountains, 1);
            for (i, day) in days.iter_mut().enumerate() {
                let salt = seed * 100 + chapter * 11 + i as u64;
                day.1 = [Mountains, Away][chance(salt + 7, 2)];
                day.2 = 1 + chance(salt, 1 + seed % 6);
            }
            sample.chapter(Journey, &days);
        }
        for number in 0..sample.known.len() {
            let grade = 2.0 + chance(seed * 991 + number as u64, 70) as f32 / 10.0;
            mark(&mut sample, number, grade);
        }
        let plan = plan(&sample);
        check(&sample, &plan);
        short += usize::from(length(&sample, &plan) < 40);
    }
    assert!(short > 50, "{short}");
}

/// Journeys with days of both sides, most of them outdoors.
#[test]
fn mixed_journeys_keep_to_two_thirds() {
    for seed in 0..60 {
        let extent = [Extent::Short, Extent::Normal, Extent::Long][chance(seed, 3)];
        let mut sample = Sample::new(ReviewKind::Mixed, extent);
        for chapter in 0..(2 + chance(seed + 9, 6)) as u64 {
            let days = 4 + chance(seed * 31 + chapter, 8) as i64;
            let mut days = row(date(chapter as u8 + 1, 1), days, Mountains, 15);
            for (i, day) in days.iter_mut().enumerate() {
                if chance(seed * 77 + chapter * 13 + i as u64, 10) < 3 {
                    day.1 = Away;
                }
            }
            sample.chapter(if chapter % 3 == 0 { Group } else { Journey }, &days);
        }
        check(&sample, &plan(&sample));
    }
}

#[test]
fn a_few_family_photos_do_not_make_a_mixed_book_shorter() {
    for few in [0, 1, 2, 3, 5, 10] {
        let mut sample = rich(Extent::Normal);
        sample.order.kind = ReviewKind::Mixed;
        if few > 0 {
            sample.chapter(month(12), &row(date(12, 1), 1, Home, few));
        }
        let plan = plan(&sample);
        check(&sample, &plan);
        let length = length(&sample, &plan);
        assert!((38..=42).contains(&length), "{few}: {length}");
    }
}

#[test]
fn the_large_fields_leave_a_day_its_only_photo() {
    for (seed, chosen) in (0..200).flat_map(|seed| [(seed, false), (seed, true)]) {
        let mut sample = sample(ReviewKind::Outdoor);
        for chapter in 0..4 {
            let mut days = row(date(2 * chapter as u8 + 1, 1), 6, Mountains, 1);
            for (i, day) in days.iter_mut().enumerate() {
                day.2 = 1 + chance(seed * 100 + chapter * 10 + i as u64, 5);
            }
            sample.chapter(Journey, &days);
        }
        for number in 0..sample.known.len() {
            let salt = seed * 1000 + number as u64;
            sample.change(number, |known| {
                if chance(salt, 4) == 0 {
                    (known.measured.width, known.measured.height) = (2700, 3600);
                }
                if chance(salt + 7, 12) == 0 {
                    known.offer.persons = vec![EMMA];
                    known.offer.faces = vec![FACE];
                }
            });
        }
        if chosen {
            sample.order.persons = vec![EMMA];
        }
        let plan = plan(&sample);
        check(&sample, &plan);
        let days = sample.outline.chapters.iter().flat_map(|c| &c.days);
        let (only, others): (Vec<_>, Vec<_>) = days.partition(|day| day.photos.len() == 1);
        // Another cover would do if it shows somebody chosen, too.
        let photos = sample.known.iter();
        let mut would_do = photos
            .filter(|known| !known.measured.portrait())
            .filter(|known| !chosen || !known.offer.persons.is_empty());
        let would_do = would_do.any(|known| {
            let mut others = others.iter();
            others.any(|day| day.photos.contains(&known.offer.id))
        });
        for only in only.iter().map(|day| Some(day.photos[0])) {
            assert!(!would_do || plan.cover != only, "{seed} {chosen}");
            assert!(plan.numbers != only, "{seed} {chosen}");
        }
    }
}

/// Without a model, one chapter by an older camera.
#[test]
fn a_softer_camera_does_not_lose_its_chapter() {
    let mut sample = rich(Extent::Normal);
    for number in 0..sample.known.len() {
        sample.change(number, |known| {
            known.mark = None;
            known.measured.exposure = 0.7;
            known.measured.sharpness = 100.0 + chance(number as u64, 1000) as f32;
        });
    }
    let before = plan(&sample).chapters[2].pages.len();
    // Four days with 30 photos each.
    for number in 270..390 {
        sample.change(number, |known| {
            known.measured.sharpness = 10.0 + chance(number as u64, 50) as f32;
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages = plan.chapters[2].pages.len();
    assert!(before > 2 && pages + 1 >= before, "{pages} of {before}");
}

#[test]
fn a_day_with_only_weak_photos_counts_as_one_photo() {
    let mut sample = sample(ReviewKind::Outdoor);
    let mut days = row(date(3, 1), 4, Mountains, 3);
    days[3].1 = Away;
    sample.chapter(Journey, &days);
    for number in 3..12 {
        mark(&mut sample, number, 3.0);
    }
    let named = Named::default();
    let lists = sample.lists();
    let supply = Supply::new(
        &sample.known,
        &lists,
        &sample.input,
        &sample.outline,
        &named,
        &sample.order,
    );
    let left: Vec<usize> = supply.of_chapter(0).collect();
    assert_eq!(stock(&supply, 0, &left, None).left, [3 + 2, 1]);
    // The day of the opener is in the book.
    let weak = left.iter().find(|&&photo| !supply.photos[photo].is_good());
    assert_eq!(stock(&supply, 0, &left, weak.copied()).left, [3 + 1, 1]);
}
