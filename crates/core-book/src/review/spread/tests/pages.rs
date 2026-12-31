//! How the photos of a chapter share its pages.

use super::*;

/// The days of the photos of each page.
fn days_of(sample: &Sample, plan: &PlannedPages, chapter: usize) -> Vec<Vec<usize>> {
    let days = &sample.outline.chapters[chapter].days;
    let day = |id: &Uuid| days.iter().position(|day| day.photos.contains(id)).unwrap();
    let pages = plan.chapters[chapter].pages.iter();
    let days = pages.map(|page| {
        let mut days: Vec<usize> = page.photos.iter().map(day).collect();
        days.sort_unstable();
        days.dedup();
        days
    });
    days.collect()
}

#[test]
fn a_page_shows_one_day_where_there_is_enough_of_it() {
    let sample = rich(Extent::Normal);
    let plan = plan(&sample);
    let days = (0..6).flat_map(|chapter| days_of(&sample, &plan, chapter));
    let days: Vec<Vec<usize>> = days.collect();
    let whole = days.iter().filter(|days| days.len() == 1).count();
    assert!(10 * whole >= 8 * days.len(), "{whole} of {}", days.len());
}

/// Six days with one photo each, in pairs at one place.
fn pairs(place: impl Fn(usize) -> Option<[f64; 2]>) -> Sample {
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(month(3), &row(date(3, 1), 6, Away, 1));
    // Bait for the cover.
    sample.chapter(month(5), &row(date(5, 1), 1, Away, 9));
    for number in 0..15 {
        let mark = if number < 6 { 6.0 } else { 9.0 };
        sample.change(number, |known| {
            known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
        });
    }
    for (number, photo) in sample.input.photos.iter_mut().take(6).enumerate() {
        photo.place = place(number);
    }
    sample
}

fn grouped(plan: &PlannedPages) -> Vec<Vec<u128>> {
    let pages = plan.chapters[0].pages.iter();
    pages.map(|page| numbers(&page.photos)).collect()
}

#[test]
fn photos_of_one_place_stand_together() {
    let pairs_first = [[1, 2], [3, 4], [5, 6]];
    // Within a kilometre, and five away.
    let near = pairs(|n| Some(km(50.0 + 5.0 * (n / 2) as f64 + 0.9 * (n % 2) as f64)));
    assert_eq!(grouped(&plan(&near)), pairs_first);
    // By what the strip says.
    let named = |sample: &Sample| {
        let strip = |n: usize| {
            (
                sample.known[n].offer.id,
                format!("Beispielspitze {}", n / 2),
            )
        };
        Named {
            strip: (0..6).map(strip).collect(),
            ..Named::default()
        }
    };
    for sample in [pairs(|_| None), pairs(|n| Some(km(50.0 + 5.0 * n as f64)))] {
        assert_eq!(grouped(&sample.planned(&named(&sample))), pairs_first);
    }
}

#[test]
fn a_photo_alone_is_a_fine_landscape_one() {
    let mut sample = rich(Extent::Long);
    for number in (0..sample.known.len()).step_by(2) {
        sample.change(number, |known| {
            (known.measured.width, known.measured.height) = (2700, 3600);
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages: Vec<&PlannedPage> = plan.chapters.iter().flat_map(|c| &c.pages).collect();
    let alone: Vec<Uuid> = pages
        .iter()
        .filter(|p| p.photos.len() == 1)
        .map(|p| p.photos[0])
        .collect();
    assert!(!alone.is_empty());
    for id in alone {
        let known = sample
            .known
            .iter()
            .find(|known| known.offer.id == id)
            .unwrap();
        assert!(!known.measured.portrait() && known.mark.unwrap().mark >= 7.5);
    }
    // Four are the exception.
    let four = pages.iter().filter(|page| page.photos.len() == 4).count();
    assert!(4 * four <= pages.len(), "{four} of {}", pages.len());
}

#[test]
fn two_pages_in_a_row_are_cut_in_different_ways() {
    for extent in [Extent::Short, Extent::Normal, Extent::Long] {
        let plan = plan(&rich(extent));
        for chapter in &plan.chapters {
            let pairs = chapter.pages.windows(2);
            assert!(pairs.clone().all(|pair| !pair[0].cut.alike(pair[1].cut)));
        }
    }
    // A month follows without a page between.
    let mut sample = sample(ReviewKind::Family);
    for at in 1..=8 {
        sample.chapter(month(at), &row(date(at, 1), 3, Home, 5));
    }
    let plan = plan(&sample);
    let cuts = plan
        .chapters
        .iter()
        .flat_map(|c| &c.pages)
        .map(|page| page.cut);
    let cuts: Vec<Cut> = cuts.collect();
    assert!(
        cuts.windows(2).all(|pair| !pair[0].alike(pair[1])),
        "{cuts:?}"
    );
}

#[test]
fn large_fields_change_sides() {
    let plan = plan(&rich(Extent::Long));
    let cuts = plan
        .chapters
        .iter()
        .flat_map(|c| &c.pages)
        .map(|page| page.cut);
    let cuts: Vec<Cut> = cuts.collect();
    assert!(
        cuts.contains(&Cut::TwoRight) && cuts.contains(&Cut::TwoLeft),
        "{cuts:?}"
    );
}

#[test]
fn people_and_views_take_turns() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(2, 2), 4, Mountains, 30));
    // Those with people are a little better.
    for number in 0..120 {
        let people = number % 2 == 0;
        sample.change(number, |known| {
            known.offer.people = u32::from(people);
            let mark = if people { 6.5 } else { 6.0 } + number as f32 / 1000.0;
            known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
        });
    }
    let plan = plan(&sample);
    let photos = on_pages(&plan.chapters[0]);
    let people = photos.iter().filter(|id| id.as_u128() % 2 == 1).count();
    assert!(
        3 * people >= photos.len() && 3 * people <= 2 * photos.len(),
        "{people} of {}",
        photos.len()
    );
}

#[test]
fn the_best_day_does_not_take_all_pages() {
    let mut sample = rich(Extent::Normal);
    // The first of the six days of a journey, with people and views.
    for number in 90..120 {
        sample.change(number, |known| {
            known.offer.people = number as u32 % 2;
            known.mark = known.mark.map(|judged| Judgement {
                mark: 9.0,
                ..judged
            });
        });
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let photos = on_pages(&plan.chapters[1]);
    let first = photos.iter().filter(|id| id.as_u128() <= 120).count();
    assert!((2..=5).contains(&first), "{first} of {}", photos.len());
}

#[test]
fn photos_in_fields_of_one_size_are_in_the_order_of_time() {
    for seed in 0..10 {
        let mut sample = rich(Extent::Normal);
        for number in 0..sample.known.len() {
            if mixed(1000 * seed + number as u64).is_multiple_of(3) {
                sample.change(number, |known| {
                    (known.measured.width, known.measured.height) = (2700, 3600);
                });
            }
        }
        for page in plan(&sample).chapters.iter().flat_map(|c| &c.pages) {
            let same = match page.cut {
                Cut::One => continue,
                Cut::Halves | Cut::ThreeTall | Cut::Four => &page.photos[..],
                _ => &page.photos[1..],
            };
            // They are numbered in the order of time.
            assert!(same.is_sorted(), "{:?}", page.cut);
        }
    }
}
