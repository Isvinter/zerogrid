//! What was recorded, below the photos of a page: that of all the days it speaks of, and
//! none twice.

use super::*;
use crate::calendar::Cut;
use crate::review::ReviewTour;
use crate::review::testing::at;
use crate::review::{ChapterKind, DayKind, Named, OUTLINE_VERSION, OutlineDay, PlannedChapter};
use crate::review::{PlannedPage, PlannedPages};

/// Date and values of each page of a chapter from 30 January to 4 February, in which on
/// each day but 2 February so many kilometres were ridden as its number says. `pages`
/// are the days whose photos lie on each.
fn told(kind: ChapterKind, unticked: &[u8], pages: &[&[u8]]) -> Vec<(String, String)> {
    let review = review(kind, unticked, pages, |_| {});
    let pages = review.chapters[0].pages.iter();
    pages.map(|p| (p.date.clone(), p.values.clone())).collect()
}

/// With tours that `change` made others.
fn review(
    kind: ChapterKind,
    unticked: &[u8],
    pages: &[&[u8]],
    change: impl Fn(&mut ReviewTour),
) -> Review {
    let mut input = ReviewInput::default();
    let photo = |day: u8| Uuid::from_u128(1_000 + u128::from(day));
    let days = [30, 31, 1, 2, 3, 4].map(|day: u8| {
        let on = date(if day > 4 { 1 } else { 2 }, day);
        let id = u128::from(day);
        if day != 2 {
            let tour = tour(id, Activity::Bike, on, [km(100.0), km(101.0)]);
            let tour = Made::with_values(tour, f64::from(day) * 1_000.0, 0.0);
            input.tours.push(tour);
        }
        OutlineDay {
            date: on,
            what: DayKind::Tour(Activity::Bike),
            tours: (day != 2)
                .then(|| Uuid::from_u128(id))
                .into_iter()
                .collect(),
            flights: Vec::new(),
            photos: vec![photo(day)],
            ticked: !unticked.contains(&day),
        }
    });
    let chapter = Chapter {
        id: Uuid::from_u128(1),
        kind,
        title: "Geheimtitel".into(),
        keywords: String::new(),
        ticked: true,
        days: days.to_vec(),
    };
    input.tours.iter_mut().for_each(change);
    let outline = Outline {
        version: OUTLINE_VERSION,
        chapters: vec![chapter],
        between: Vec::new(),
        loose: Vec::new(),
        hints: Vec::new(),
    };
    let pages = pages.iter().map(|days| PlannedPage {
        cut: Cut::of(days.len())[0],
        photos: days.iter().map(|day| photo(*day)).collect(),
    });
    let plan = PlannedPages {
        cover: None,
        numbers: None,
        chapters: vec![PlannedChapter {
            opener: None,
            pages: pages.collect(),
            spare: Vec::new(),
        }],
    };
    let source = Source {
        order: &order(ReviewKind::Mixed),
        outline: &outline,
        input: &input,
        named: &Named::default(),
        dir: Path::new(""),
    };
    source.filled(plan, BTreeMap::new(), None, Vec::new())
}

#[track_caller]
fn assert_told(told: &[(String, String)], expected: &[(&str, &str)]) {
    let told: Vec<(&str, &str)> = told.iter().map(|(d, v)| (&**d, &**v)).collect();
    assert_eq!(told, expected);
}

const JOURNEY: ChapterKind = ChapterKind::Journey;

#[test]
fn a_day_without_a_photo_counts_within_a_span() {
    let pages = told(JOURNEY, &[], &[&[30, 1]]);
    assert_told(&pages, &[("30. Januar – 1. Februar", "62 km")]);
    // But not one that the user left out, nor one beyond its ends.
    let pages = told(JOURNEY, &[31], &[&[30, 1]]);
    assert_told(&pages, &[("30. Januar – 1. Februar", "31 km")]);
}

#[test]
fn a_day_on_several_pages_has_its_values_on_the_first() {
    let pages = told(JOURNEY, &[], &[&[3], &[3], &[3, 4], &[4]]);
    let expected = [
        ("3. Februar", "3 km"),
        ("3. Februar", ""),
        ("3. – 4. Februar", "4 km"),
        ("4. Februar", ""),
    ];
    assert_told(&pages, &expected);
}

#[test]
fn spans_that_overlap_count_each_day_once() {
    let pages = told(JOURNEY, &[], &[&[30, 1], &[31, 3], &[2], &[1, 4]]);
    let expected = [
        ("30. Januar – 1. Februar", "62 km"),
        // The 1st stands above, on the 2nd was nothing.
        ("31. Januar – 3. Februar", "3 km"),
        ("2. Februar", ""),
        ("1. – 4. Februar", "4 km"),
    ];
    assert_told(&pages, &expected);
}

#[test]
fn a_month_has_no_values() {
    let month = ChapterKind::Month {
        year: 2030,
        month: 2,
    };
    let pages = told(month, &[], &[&[1, 3], &[4]]);
    assert_told(&pages, &[("1. – 3. Februar", ""), ("4. Februar", "")]);
}

/// The tour that begins on the 30th goes on until 1 February.
fn long(pages: &[&[u8]]) -> Review {
    review(JOURNEY, &[31, 1], pages, |tour| {
        if tour.start.date() == date(1, 30) {
            tour.end = at(date(2, 1), 600);
        }
    })
}

#[test]
fn a_tour_of_several_days_has_its_values_where_all_of_them_are() {
    let told = |pages: &[&[u8]]| -> Vec<(String, String)> {
        let review = long(pages);
        // At the beginning of the chapter it counts in any case.
        assert_eq!(review.chapters[0].values, "3 Touren · 37 km");
        let pages = review.chapters[0].pages.iter();
        pages.map(|p| (p.date.clone(), p.values.clone())).collect()
    };
    let expected = [("30. Januar", ""), ("3. Februar", "3 km")];
    assert_told(&told(&[&[30], &[3]]), &expected);
    // The first page has not used it up.
    let expected = [("30. Januar", ""), ("30. Januar – 3. Februar", "33 km")];
    assert_told(&told(&[&[30], &[30, 3]]), &expected);
}
