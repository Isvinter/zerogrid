use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::super::testing::*;
use super::super::{ChapterKind, DayKind, Extent, OutlineDay, ReviewKind, Standing};
use super::*;
use crate::calendar::fields::fields_in;
use crate::calendar::{Shot, frame};
use crate::describe::Shows;
use crate::select::Judgement;
use ChapterKind::{Group, Journey, Month};
use DayKind::{Away, Home, Mountains};

mod extent;
mod large;
mod pages;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);
const FACE: [f32; 4] = [0.45, 0.4, 0.1, 0.12];

fn sample(kind: ReviewKind) -> Sample {
    Sample::new(kind, Extent::Normal)
}

fn plan(sample: &Sample) -> PlannedPages {
    sample.planned(&Named::default())
}

fn month(month: u8) -> ChapterKind {
    Month { year: 2030, month }
}

/// All on a page, also twice if they are.
fn standing(plan: &PlannedPages) -> Vec<Uuid> {
    let chapters = plan.chapters.iter();
    let in_chapters = chapters.flat_map(|c| c.opener.into_iter().chain(on_pages(c)));
    let large = plan.cover.into_iter().chain(plan.numbers);
    large.chain(in_chapters).collect()
}

fn on_pages(chapter: &PlannedChapter) -> Vec<Uuid> {
    let pages = chapter.pages.iter();
    pages.flat_map(|page| page.photos.clone()).collect()
}

/// Cover, map, numbers and the last page are counted.
fn length(sample: &Sample, plan: &PlannedPages) -> usize {
    let counted = sample.order.kind != ReviewKind::Family;
    let openers = plan.chapters.iter().filter(|c| c.opener.is_some()).count();
    let pages: usize = plan.chapters.iter().map(|c| c.pages.len()).sum();
    2 + 2 * usize::from(counted) + openers + pages
}

/// Everything that holds for each review.
fn check(sample: &Sample, plan: &PlannedPages) {
    assert_eq!(plan.chapters.len(), sample.outline.chapters.len());
    let standing = standing(plan);
    let once: HashSet<&Uuid> = standing.iter().collect();
    assert_eq!(once.len(), standing.len(), "twice");
    let known: HashMap<Uuid, &Known> = sample.known.iter().map(|k| (k.offer.id, k)).collect();
    for (at, (planned, chapter)) in plan
        .chapters
        .iter()
        .zip(&sample.outline.chapters)
        .enumerate()
    {
        let ticked = |day: &&OutlineDay| chapter.ticked && day.ticked;
        let days: Vec<&OutlineDay> = chapter.days.iter().filter(ticked).collect();
        let day_of = |id: &Uuid| days.iter().position(|day| day.photos.contains(id));
        let photos: Vec<Uuid> = planned
            .opener
            .into_iter()
            .chain(on_pages(planned))
            .collect();
        // Every day comes before one has a third.
        let mut counts = vec![0; days.len()];
        for photo in &photos {
            counts[day_of(photo).expect("of another chapter or day")] += 1;
        }
        let usable = |day: &&OutlineDay| {
            day.photos
                .iter()
                .any(|id| known.contains_key(id) && !once.contains(id))
        };
        let missing = days
            .iter()
            .zip(&counts)
            .any(|(day, n)| *n == 0 && usable(day));
        assert!(
            !missing || counts.iter().all(|n| *n <= 2),
            "chapter {at}: {counts:?}"
        );
        assert!(planned.spare.len() <= 12);
        for spare in &planned.spare {
            assert!(!once.contains(spare) && day_of(spare).is_some());
        }
        // In the order of time.
        let mut before = None;
        for page in &planned.pages {
            assert_eq!(page.photos.len(), page.cut.count());
            let times = page.photos.iter().map(|id| known[id].offer.taken);
            let (first, last) = (times.clone().min(), times.max());
            assert!(before <= first, "chapter {at}");
            before = last;
        }
    }
}

/// Six chapters with more photos than there is room for.
fn rich(extent: Extent) -> Sample {
    let mut sample = Sample::new(ReviewKind::Outdoor, extent);
    for (month, days) in [(1, 3), (3, 6), (5, 4), (6, 10), (8, 5), (10, 4)] {
        let kind = if days > 4 { Journey } else { Group };
        sample.chapter(kind, &row(date(month, 2), days, Mountains, 30));
    }
    sample
}

#[test]
fn who_was_chosen_goes_first() {
    let mut sample = sample(ReviewKind::Outdoor);
    for month in [2, 5, 8] {
        sample.chapter(Journey, &row(date(month, 2), 5, Mountains, 20));
    }
    let mut chosen = HashSet::new();
    for number in 0..300 {
        let who = if number % 4 == 0 { EMMA } else { OMA };
        sample.change(number, |known| {
            known.offer.persons = vec![who];
            known.offer.faces = vec![FACE];
        });
        if who == EMMA {
            chosen.insert(sample.known[number].offer.id);
        }
    }
    let share = |sample: &Sample| {
        let plan = plan(sample);
        check(sample, &plan);
        let standing = standing(&plan);
        let with = standing.iter().filter(|id| chosen.contains(id)).count();
        let openers = plan
            .chapters
            .iter()
            .filter_map(|c| c.opener)
            .chain(plan.cover);
        (
            with as f32 / standing.len() as f32,
            openers.filter(|id| chosen.contains(id)).count(),
        )
    };
    assert!(share(&sample).0 < 0.5);
    sample.order.persons = vec![EMMA];
    let (all, large) = share(&sample);
    assert!(all > 0.7, "{all}");
    assert_eq!(large, 4);
}

#[test]
fn a_series_is_in_the_book_once() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(2, 2), 3, Mountains, 30));
    // Five each a minute apart, which look the same.
    for number in 0..90 {
        let first = number / 5 * 5;
        let taken = at(
            date(2, 2 + (number / 30) as u8),
            480 + 20 * first as i64 % 600 + number as i64 % 5,
        );
        let print = mixed(first as u64);
        sample.change(number, |known| {
            known.offer.taken = taken;
            known.measured.print = print;
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let standing = standing(&plan);
    let series: HashSet<u128> = standing.iter().map(|id| (id.as_u128() - 1) / 5).collect();
    assert_eq!(series.len(), standing.len());
    assert!(standing.len() > 9);
}

#[test]
fn a_poor_photo_stands_only_for_a_day_that_would_be_missing() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(2, 2), 4, Mountains, 4));
    for number in 0..16 {
        // The last day has nothing else.
        let mark = if number % 4 == 0 || number >= 12 {
            2.0 + number as f32 / 100.0
        } else {
            6.0
        };
        sample.change(number, |known| {
            known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let poor = |ids: &[Uuid]| {
        let poor = numbers(ids)
            .into_iter()
            .filter(|id| (id - 1) % 4 == 0 || *id > 12);
        poor.collect::<Vec<u128>>()
    };
    assert_eq!(poor(&standing(&plan)), [16]);
    assert!(poor(&plan.chapters[0].spare).is_empty());
}

#[test]
fn signs_and_maps_are_not_in_it() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(2, 2), 3, Mountains, 6));
    for number in [0, 7] {
        sample.input.photos[number].words = vec!["Wanderkarte".into(), "Schild".into()];
        sample.change(number, |known| {
            known.offer.shows = Some(Shows::Detail);
            known.mark = known.mark.map(|judged| Judgement {
                mark: 9.0,
                ..judged
            });
        });
    }
    // Also if somebody lists them.
    let ids: Vec<Uuid> = sample.known.iter().map(|known| known.offer.id).collect();
    let Sample {
        input,
        outline,
        order,
        known,
    } = &sample;
    let plan = spread(known, &[ids], input, outline, &Named::default(), order);
    check(&sample, &plan);
    let told = standing(&plan)
        .into_iter()
        .chain(plan.chapters[0].spare.clone());
    assert!(told.into_iter().all(|id| ![1, 8].contains(&id.as_u128())));
}

#[test]
fn without_a_model_it_goes_by_what_was_measured() {
    let mut sample = rich(Extent::Normal);
    for number in 0..sample.known.len() {
        sample.change(number, |known| {
            known.mark = None;
            known.offer.shows = None;
            // Every other one is blurred.
            known.measured.sharpness = if number % 2 == 0 {
                1.0
            } else {
                100.0 + number as f32
            };
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let length = length(&sample, &plan);
    assert!((34..=46).contains(&length), "{length}");
    let standing = standing(&plan);
    let sharp = standing.iter().filter(|id| id.as_u128() % 2 == 0).count();
    assert!(
        sharp as f32 > 0.9 * standing.len() as f32,
        "{sharp} of {}",
        standing.len()
    );
}

#[test]
fn the_best_are_kept_to_change_for() {
    let sample = rich(Extent::Normal);
    let plan = plan(&sample);
    let mark = |id: &Uuid| {
        let known = sample.known.iter().find(|known| known.offer.id == *id);
        known.unwrap().mark.unwrap().mark
    };
    let spare: Vec<f32> = plan.chapters[0].spare.iter().map(mark).collect();
    assert_eq!(spare.len(), 12);
    assert!(spare[0] > spare[11]);
}

#[test]
fn the_order_of_the_input_does_not_matter() {
    let mut sample = rich(Extent::Normal);
    // Many are equally good, of the same time.
    for number in 0..sample.known.len() {
        sample.change(number, |known| {
            known.mark = known.mark.map(|j| Judgement {
                mark: j.mark.round(),
                ..j
            });
            known.measured.sharpness = 1.0;
            known.offer.taken = at(known.offer.taken.date(), 0);
        });
    }
    let first = plan(&sample);
    check(&sample, &first);
    let mut lists = sample.lists();
    for list in &mut lists {
        list.reverse();
    }
    sample.known.rotate_left(77);
    sample.input.photos.rotate_left(123);
    for day in sample.outline.chapters.iter_mut().flat_map(|c| &mut c.days) {
        day.photos.reverse();
    }
    assert_eq!(plan(&sample), first);
    let listed: HashSet<Uuid> = lists.iter().flatten().copied().collect();
    let mut known = sample.known.clone();
    known.retain(|known| listed.contains(&known.offer.id));
    let Sample {
        input,
        outline,
        order,
        ..
    } = &sample;
    assert_eq!(
        spread(&known, &lists, input, outline, &Named::default(), order),
        first
    );
}

#[test]
fn nothing_gives_nothing() {
    assert_eq!(plan(&sample(ReviewKind::Mixed)), PlannedPages::default());
    let mut sample = sample(ReviewKind::Mixed);
    sample.chapter(Group, &row(date(2, 2), 3, Mountains, 9));
    sample.outline.chapters[0].ticked = false;
    let plan = plan(&sample);
    assert_eq!((plan.cover, standing(&plan).len()), (None, 0));
    // A copy that could not be measured.
    let mut sample = Sample::new(ReviewKind::Mixed, Extent::Short);
    sample.chapter(Group, &row(date(2, 2), 1, Mountains, 1));
    sample.change(0, |known| known.measured.width = 0);
    assert!(standing(&plan_of(&sample)).is_empty());
}

fn plan_of(sample: &Sample) -> PlannedPages {
    plan(sample)
}

#[test]
fn four_hundred_photos_are_spread_quickly() {
    let mut sample = rich(Extent::Long);
    for number in 0..sample.known.len() {
        let faces = (0..number % 6).map(|i| [0.05 + 0.15 * i as f32, 0.3, 0.1, 0.15]);
        let faces: Vec<_> = faces.collect();
        sample.change(number, |known| known.offer.faces = faces.clone());
    }
    let lists = sample.lists();
    assert_eq!(lists.iter().map(Vec::len).sum::<usize>(), 400);
    let begun = Instant::now();
    let plan = plan(&sample);
    assert!(begun.elapsed() < Duration::from_secs(5));
    check(&sample, &plan);
}

#[test]
fn any_year_keeps_the_rules() {
    for seed in 0..40_u64 {
        let chance = |of: u64, salt: u64| (mixed(1000 * seed + salt) % of) as usize;
        let kind = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed][chance(3, 0)];
        let extent = [Extent::Short, Extent::Normal, Extent::Long][chance(3, 1)];
        let mut sample = Sample::new(kind, extent);
        for at in 0..1 + chance(12, 2) as u64 {
            let days = 1 + chance(14, 3 + 10 * at) as i64;
            let photos = chance(12, 4 + 10 * at);
            let what = [Mountains, Away, Home][chance(3, 5 + 10 * at)];
            let kind = [Group, Journey, month(at as u8 + 1)][chance(3, 6 + 10 * at)];
            let mut days = row(date(at as u8 + 1, 1), days, what, photos);
            for (i, day) in days.iter_mut().enumerate() {
                day.2 = day.2.min(1 + chance(20, 100 + 50 * at + i as u64));
            }
            sample.chapter(kind, &days);
        }
        for number in 0..sample.known.len() {
            let chance = |of: u64, salt: u64| mixed(seed + 7919 * number as u64 + salt) % of;
            sample.change(number, |known| {
                if chance(3, 1) == 0 {
                    (known.measured.width, known.measured.height) = (2700, 3600);
                }
                let mark = 1.0 + chance(80, 2) as f32 / 10.0;
                known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
                known.offer.faces = vec![FACE; chance(3, 3) as usize];
                if chance(9, 4) == 0 {
                    known.offer.taken = at(known.offer.taken.date(), 0);
                }
            });
        }
        let plan = plan(&sample);
        check(&sample, &plan);
        for (planned, chapter) in plan.chapters.iter().zip(&sample.outline.chapters) {
            let photos: usize = chapter.days.iter().map(|day| day.photos.len()).sum();
            let opener = !matches!(chapter.kind, Month { .. });
            assert_eq!(planned.opener.is_some(), opener && photos > 0);
            assert_eq!(planned.pages.is_empty(), photos <= usize::from(opener));
        }
    }
}

#[test]
fn a_plan_tells_nothing_private() {
    let told = format!("{:?}", plan(&rich(Extent::Short)));
    assert!(!told.contains("eheim"));
}
