//! What a review has on its pages, whoever helped with it.

use std::collections::HashSet;

use super::*;
use crate::review::ReviewChapter;

#[test]
fn a_review_of_each_kind_is_made_without_a_model() {
    needs_ffmpeg!();
    let files = Files::year(5);
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let (review, _) = files.of_kind(kind, &NOBODY);
        assert_eq!(
            (review.version, review.id),
            (crate::review::REVIEW_VERSION, Uuid::nil())
        );
        assert_eq!(review.order, order(kind));
        assert_eq!(review.cover.title, "Geheimjahr");
        assert_eq!(review.cover.below, "Geheimzeile");
        assert!(review.cover.photo.is_some());
        assert_ne!(review.cover.colour, [0; 3]);
        assert!(
            review
                .chapters
                .iter()
                .all(|chapter| chapter.colour != [0; 3])
        );

        let pages = review.pages();
        let counts = kind != ReviewKind::Family;
        assert_eq!(pages.contains(&ReviewPage::Numbers), counts);
        assert_eq!(pages.contains(&ReviewPage::Closing), counts);
        // Without heights there is only one with lines, and a family book draws none.
        assert_eq!(pages.contains(&ReviewPage::Map), counts);
        let openers = pages
            .iter()
            .filter(|page| matches!(page, ReviewPage::Opener(_)));
        let journeys = match kind {
            ReviewKind::Outdoor => 2,
            ReviewKind::Family => 1,
            ReviewKind::Mixed => 3,
        };
        assert_eq!(openers.count(), journeys);
        assert_eq!(review.numbers.photo.is_some(), counts);
        // The month of the family is a chapter only where the family counts.
        let has_month = review.chapters.iter().any(|chapter| chapter.month);
        assert_eq!(has_month, kind != ReviewKind::Outdoor);
        for chapter in &review.chapters {
            assert!(!chapter.when.is_empty());
            assert_eq!(chapter.text.is_empty(), chapter.month);
            for page in &chapter.pages {
                assert_eq!(page.photos.len(), page.cut.count());
                assert!(page.photos.iter().all(Option::is_some));
                assert!(!page.date.is_empty());
            }
        }
        // All that is on a page is known, and what is known is for a chapter.
        for photo in standing(&review) {
            assert!(review.photos.contains_key(&photo));
        }
        for photo in review.photos.values() {
            assert!(!photo.months.is_empty());
            assert!(photo.months.iter().all(|at| *at < review.chapters.len()));
            assert!(photo.weight > 0.0 && !photo.tones.is_empty());
        }
        assert!(files.pdf("made", &review).starts_with(b"%PDF"));
    }
}

#[test]
fn with_heights_each_kind_has_a_map() {
    needs_ffmpeg!();
    let mut files = Files::year(1);
    files.ground = Box::new(Hills);
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let (review, _) = files.of_kind(kind, &NOBODY);
        assert!(review.pages().contains(&ReviewPage::Map));
        let relief = review.map.as_ref().unwrap().main.relief.clone().unwrap();
        assert!(files.folder("made").join(relief).exists());
        assert!(files.pdf("made", &review).starts_with(b"%PDF"));
    }
}

/// All photos on the pages.
fn standing(review: &Review) -> Vec<Uuid> {
    let chapters = review.chapters.iter();
    let of_chapters = chapters.flat_map(|chapter| {
        let pages = chapter.pages.iter().flat_map(|page| &page.photos);
        pages.chain([&chapter.opener])
    });
    let others = [&review.cover.photo, &review.numbers.photo];
    of_chapters.chain(others).filter_map(|id| *id).collect()
}

fn by_bike(review: &Review) -> &ReviewChapter {
    let mut chapters = review.chapters.iter();
    chapters.find(|c| c.when == "3. – 6. August").unwrap()
}

#[test]
fn a_chapter_has_its_days_values_and_way() {
    needs_ffmpeg!();
    let files = Files::year(5);
    let (review, _) = files.of_kind(ReviewKind::Mixed, &NOBODY);
    let bike = by_bike(&review);
    assert_eq!(bike.text, PLAIN_BIKE);
    assert_eq!(bike.values, "4 Touren · 240 km · 2.000 Hm");
    assert_eq!(bike.way.len(), 4);
    assert!(!bike.pages.is_empty());
    // Each day has 60 km, which stand on the first page that speaks of it.
    let mut told = HashSet::new();
    for page in &bike.pages {
        let date = page.date.strip_suffix(" August").unwrap();
        let days: Vec<u32> = date
            .split(" – ")
            .map(|day| day.trim_end_matches('.').parse().unwrap())
            .collect();
        let new = (days[0]..=days[days.len() - 1])
            .filter(|day| told.insert(*day))
            .count();
        let km = format!("{} km", 60 * new);
        match new {
            0 => assert_eq!(page.values, "", "{date}"),
            _ => assert!(page.values.contains(&km), "{date}: {}", page.values),
        }
    }
    assert_eq!(told, HashSet::from([3, 4, 5, 6]));
    // Nothing was recorded on ski and with the family.
    for other in review.chapters.iter().filter(|c| c.when != bike.when) {
        assert!(other.way.is_empty() && other.values.is_empty());
        assert!(other.pages.iter().all(|page| page.values.is_empty()));
    }

    // The way is in the order of time, whatever that of the input.
    let mut files = files;
    files.input.tours.reverse();
    let (turned, _) = files.of_kind(ReviewKind::Mixed, &NOBODY);
    assert!(by_bike(&turned).way == bike.way);

    // A book for the family counts nothing.
    let (review, _) = files.of_kind(ReviewKind::Family, &NOBODY);
    for chapter in &review.chapters {
        assert!(chapter.values.is_empty());
        assert!(chapter.pages.iter().all(|page| page.values.is_empty()));
    }
}

#[test]
fn what_has_no_tick_is_not_in_it() {
    needs_ffmpeg!();
    let files = Files::year(5);
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&files.input, kind);
    assert_eq!(outline.chapters.len(), 4);
    let [ski, june, bike, month] = &mut outline.chapters[..] else {
        unreachable!()
    };
    ski.ticked = false;
    june.days.iter_mut().for_each(|day| day.ticked = false);
    bike.days[0].ticked = false;
    // A month without a day has nothing to show, not even its name.
    month.days.iter_mut().for_each(|day| day.ticked = false);
    let left_out: Vec<Uuid> = bike.days[0].photos.clone();
    let mut done = ReviewDone::default();
    let run = to_the_end();
    let made = files.make("made", &order(kind), &outline, &NOBODY, &mut done, &run);
    let (review, _) = made.unwrap();
    assert_eq!(review.chapters.len(), 1);
    // As the outline counts, by which the user gives its keywords.
    assert_eq!(review.page_name(ReviewPage::Opener(0)), "Kapitel 3, Anfang");
    assert_eq!(review.chapters[0].when, "4. – 6. August");
    assert_eq!(review.chapters[0].way.len(), 3);
    assert!(!review.chapters[0].pages.is_empty());
    assert!(
        left_out
            .iter()
            .all(|photo| !review.photos.contains_key(photo))
    );
    // Its photos are of the first chapter there is, not of the second.
    assert!(review.photos.values().all(|photo| photo.months == [0]));
}

#[test]
fn a_title_of_the_user_stays() {
    needs_ffmpeg!();
    let files = Files::year(2);
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&files.input, kind);
    let others: Vec<String> = outline.chapters.iter().map(|c| c.title.clone()).collect();
    outline.chapters[1].title = "Emmas Reise".into();
    outline.chapters[1].own_title = true;
    let mut done = ReviewDone::default();
    let model = Model::new();
    let run = to_the_end();
    let made = files.make(
        "made",
        &order(kind),
        &outline,
        &model.all(),
        &mut done,
        &run,
    );
    let titles = made.unwrap().0.chapters.into_iter().map(|c| c.title);
    let titles: Vec<String> = titles.collect();
    assert_eq!(titles, [&others[0], "Emmas Reise", &others[2], &others[3]]);
    // Also the writer knows it.
    let orders = model.orders.borrow();
    assert!(orders.iter().any(|order| order.contains("Emmas Reise")));
}

#[test]
fn a_year_without_anything_has_a_cover_only() {
    let files = Files::of(ReviewInput::default());
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let (review, remarks) = files.of_kind(kind, &NOBODY);
        assert_eq!(review.pages(), [ReviewPage::Cover]);
        let told = "In diesem Zeitraum gibt es nicht genug für ein Kapitel";
        assert_eq!(remarks, [told]);
    }
}
