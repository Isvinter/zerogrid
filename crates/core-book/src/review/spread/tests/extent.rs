//! How long the book is, and how many pages each chapter has.

use super::*;

#[test]
fn a_rich_year_has_the_extent_wished_for() {
    for (extent, pages) in [
        (Extent::Short, 20.0),
        (Extent::Normal, 40.0),
        (Extent::Long, 60.0),
    ] {
        let sample = rich(extent);
        let plan = plan(&sample);
        check(&sample, &plan);
        let length = length(&sample, &plan) as f32;
        assert!((length / pages - 1.0).abs() <= 0.15, "{length} of {pages}");
    }
}

#[test]
fn a_chapter_with_more_photos_has_more_pages_but_at_most_a_third() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(1, 2), 14, Mountains, 80));
    for month in [3, 5, 7, 9] {
        sample.chapter(Group, &row(date(month, 2), 3, Mountains, 20));
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages: Vec<usize> = plan.chapters.iter().map(|c| c.pages.len()).collect();
    assert!(
        pages[1..].iter().all(|&few| 2 * few <= pages[0]),
        "{pages:?}"
    );
    assert!(pages[0] <= 40 / 3, "{pages:?}");
}

#[test]
fn many_chapters_make_the_book_longer_rather_than_lose_one() {
    let mut sample = Sample::new(ReviewKind::Outdoor, Extent::Short);
    for month in 1..=12 {
        sample.chapter(Group, &row(date(month, 2), 3, Mountains, 10));
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let whole = |c: &PlannedChapter| c.opener.is_some() && c.pages.len() == 1;
    assert!(plan.chapters.iter().all(whole));
}

#[test]
fn one_photo_is_an_opener_and_two_are_an_opener_and_a_page() {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Group, &row(date(2, 2), 1, Mountains, 1));
    sample.chapter(Group, &row(date(3, 2), 1, Mountains, 2));
    sample.chapter(Group, &row(date(4, 2), 1, Mountains, 0));
    let without_cover = plan(&sample);
    check(&sample, &without_cover);
    let shape = |plan: &PlannedPages| {
        let chapters = plan.chapters.iter();
        let shape = chapters.map(|c| (c.opener.is_some(), c.pages.len()));
        shape.collect::<Vec<_>>()
    };
    assert_eq!(shape(&without_cover), [(true, 0), (true, 1), (false, 0)]);
    // The chapters come before the cover.
    assert_eq!((without_cover.cover, without_cover.numbers), (None, None));
    sample.chapter(Group, &row(date(5, 2), 1, Mountains, 4));
    let plan = plan(&sample);
    check(&sample, &plan);
    assert_eq!(shape(&plan)[..3], shape(&without_cover));
    assert!(plan.cover.is_some() && plan.numbers.is_some());
}

#[test]
fn a_month_has_no_opener() {
    let mut sample = sample(ReviewKind::Family);
    sample.chapter(month(3), &row(date(3, 1), 8, Home, 4));
    sample.chapter(month(4), &row(date(4, 1), 1, Home, 1));
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!(plan.chapters.iter().all(|c| c.opener.is_none()));
    assert!(plan.chapters[0].pages.len() > 2);
    assert_eq!(plan.chapters[1].pages.len(), 1);
    // A book for the family has no page with numbers.
    assert_eq!(plan.numbers, None);
}

#[test]
fn few_photos_make_a_shorter_book() {
    let mut sample = Sample::new(ReviewKind::Outdoor, Extent::Long);
    sample.chapter(Journey, &row(date(3, 2), 3, Mountains, 4));
    sample.chapter(Group, &row(date(6, 2), 3, Mountains, 3));
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!((8..=15).contains(&length(&sample, &plan)));
}

#[test]
fn a_mixed_book_is_neither_all_outdoors_nor_all_family() {
    // Nine of ten photos are of days outdoors, then of others.
    for (many, few) in [(Mountains, Home), (Home, Mountains)] {
        for extent in [Extent::Short, Extent::Normal, Extent::Long] {
            let mut sample = Sample::new(ReviewKind::Mixed, extent);
            for month in [1, 4, 7] {
                sample.chapter(Journey, &row(date(month, 2), 9, many, 30));
            }
            sample.chapter(month(9), &row(date(9, 1), 9, few, 10));
            let plan = plan(&sample);
            check(&sample, &plan);
            let of_many: HashSet<u128> = (1..=810).collect();
            let pages: Vec<&PlannedPage> = plan.chapters.iter().flat_map(|c| &c.pages).collect();
            let many = pages
                .iter()
                .filter(|page| of_many.contains(&page.photos[0].as_u128()));
            let (many, all) = (many.count(), pages.len());
            assert!(3 * many <= 2 * all, "{many} of {all}");
        }
    }
}

#[test]
fn a_journey_that_is_both_is_mixed_as_well() {
    let mut sample = sample(ReviewKind::Mixed);
    let mut days = row(date(7, 1), 12, Mountains, 30);
    days.extend(row(date(7, 13), 6, Away, 6));
    sample.chapter(Journey, &days);
    let plan = plan(&sample);
    check(&sample, &plan);
    let pages = &plan.chapters[0].pages;
    let outdoors = pages.iter().filter(|page| page.photos[0].as_u128() <= 360);
    assert!(3 * outdoors.count() <= 2 * pages.len() + 2);
}

#[test]
fn a_mixed_book_without_family_photos_is_as_long_as_any() {
    let mut sample = rich(Extent::Normal);
    sample.order.kind = ReviewKind::Mixed;
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!((34..=46).contains(&length(&sample, &plan)));
}
