//! What is written on the pages.

use super::*;
use crate::render::tests::{missing_glyphs, texts};
use crate::review::{BetweenBars, ReviewChapter};

/// Texts of a page with where they are, but for those in the strip below photos.
fn check(t: &Typeset, number: usize, page: ReviewPage) {
    let all = texts(t, number);
    for (text, [left, top, right, bottom]) in &all {
        let told = format!("{page:?} {:?}: {left} {top} {right} {bottom}", text.text);
        assert!(*left >= 11.99 && *right <= 285.01, "{told}");
        match page {
            // The strip is only 24 mm high.
            ReviewPage::Photos(..) => assert!(*top >= 187.5 && *bottom <= 205.5, "{told}"),
            _ => assert!(*top >= 11.99 && *bottom <= 198.01, "{told}"),
        }
    }
    // None on another; the lines of a text may touch.
    for (at, (one, a)) in all.iter().enumerate() {
        for (other, b) in &all[at + 1..] {
            let over = |axis: usize| a[axis + 2].min(b[axis + 2]) - a[axis].max(b[axis]);
            let both = over(0) > 0.1 && over(1) > 0.1 * one.size.to_mm();
            assert!(!both, "{page:?}: {:?} on {:?}", one.text, other.text);
        }
    }
}

fn check_all(review: &Review) -> Typeset {
    let dir = folder(review);
    let t = whole(review, dir.path(), Purpose::Screen).unwrap();
    assert_eq!(missing_glyphs(&t), 0);
    for (number, page) in review.pages().into_iter().enumerate() {
        check(&t, number, page);
        // Beside the photo, not on it.
        if !matches!(page, ReviewPage::Photos(..)) {
            let photo = review.fields_on(page);
            let end = photo.first().map_or(0.0, |(field, _)| field.x + field.w);
            let starts = texts(&t, number).into_iter().map(|(_, at)| at[0]);
            let first = starts.fold(f64::MAX, f64::min);
            assert!(first >= f64::from(end) + 11.9, "{page:?} {first}");
        }
    }
    t
}

fn all_text(t: &Typeset, page: usize) -> String {
    let texts = texts(t, page);
    let texts: Vec<&str> = texts.iter().map(|(text, _)| text.text.as_str()).collect();
    texts.join(" ")
}

/// So many characters of made-up words.
fn long(chars: usize) -> String {
    let words = "Unterwegs zwischen den Hügeln und am Wasser entlang, bis es Abend wurde. ";
    words.chars().cycle().take(chars - 1).chain(['X']).collect()
}

#[test]
fn everything_keeps_its_distance() {
    for kind in [ReviewKind::Outdoor, ReviewKind::Family] {
        check_all(&sample(kind));
    }
}

#[test]
fn long_texts_are_whole_and_in_their_place() {
    let mut review = sample(ReviewKind::Mixed);
    review.cover.title = long(80);
    review.cover.below = long(80);
    for chapter in &mut review.chapters {
        chapter.title = long(80);
        chapter.when = "30. Dezember 2030 – 2. Januar 2031".into();
        chapter.text = long(420);
        chapter.values = "12 Touren · 1.234 km · 12.340 Hm · 12 Flüge, über 12:12 h".into();
        // As high as it can be.
        chapter.way = vec![vec![[0.0, 0.0], [0.6, 1.0]]];
        for page in &mut chapter.pages {
            page.date = "30. Dezember 2030 – 2. Januar 2031".into();
            page.place = long(60);
            page.values = "1.234 km · 12.340 Hm · 12 Flüge, über 12:12 h".into();
        }
    }
    for tall in [false, true] {
        if tall {
            // Beside a portrait there is more room.
            let portrait = review.numbers.photo;
            review.cover.photo = portrait;
            review.chapters[0].opener = portrait;
        }
        let t = check_all(&review);
        for (number, page) in review.pages().into_iter().enumerate() {
            let text = all_text(&t, number);
            match page {
                // Only the name of a month may end early.
                ReviewPage::Photos(3, 0) => {}
                _ => assert!(!text.contains('…'), "{page:?} {text}"),
            }
        }
    }
}

#[test]
fn what_is_much_too_long_ends_at_a_word() {
    let mut review = sample(ReviewKind::Mixed);
    let endless = "Unterwegs ".repeat(400);
    let word = "Donaudampfschifffahrt".repeat(20);
    for text in [&endless, &word] {
        review.cover.title = text.clone();
        review.cover.below = text.clone();
        for chapter in &mut review.chapters {
            chapter.title = text.clone();
            chapter.when = text.clone();
            chapter.text = text.clone();
            chapter.values = text.clone();
            for page in &mut chapter.pages {
                page.date = text.clone();
                page.place = text.clone();
                page.values = text.clone();
            }
        }
        for row in &mut review.numbers.rows {
            (row.name, row.count) = (text.clone(), text.clone());
            (row.far, row.up) = (text.clone(), text.clone());
        }
        review.numbers.figures[0] = (text.clone(), text.clone());
        review.numbers.unrecorded = text.clone();
        let t = check_all(&review);
        for (number, page) in review.pages().into_iter().enumerate() {
            let all = all_text(&t, number);
            assert_eq!(all.contains('…'), page != ReviewPage::Closing, "{page:?}");
            if text == &endless {
                assert_eq!(all.matches('…').count(), all.matches("Unterwegs…").count());
            }
        }
    }
}

#[test]
fn texts_are_printed_as_they_are() {
    let markup = r#"#panic() $x$ "a" *b* [c] <d>"#;
    let mut review = sample(ReviewKind::Outdoor);
    review.cover.title = markup.into();
    review.chapters[1].text = markup.into();
    review.chapters[1].pages[0].place = markup.into();
    let dir = folder(&review);
    for page in [
        ReviewPage::Cover,
        ReviewPage::Opener(1),
        ReviewPage::Photos(1, 0),
    ] {
        let t = set(&review, &[page], 0, dir.path(), DPI, 0.0).unwrap();
        let without_blanks = |text: &str| text.replace(' ', "");
        let all = without_blanks(&all_text(&t, 0));
        assert!(all.contains(&without_blanks(markup)), "{all}");
    }
    // Signs the font does not have.
    review.cover.title = "Berge 🏔 2030".into();
    let t = set(&review, &[ReviewPage::Cover], 0, dir.path(), DPI, 0.0).unwrap();
    assert_eq!(missing_glyphs(&t), 0);
}

#[test]
fn the_title_is_as_large_as_its_room() {
    let mut review = sample(ReviewKind::Outdoor);
    let size = |review: &Review| {
        let dir = folder(review);
        let t = set(review, &[ReviewPage::Cover], 0, dir.path(), DPI, 0.0).unwrap();
        texts(&t, 0)[0].0.size.to_mm()
    };
    // Beside a landscape photo there are 68 mm.
    let beside = size(&review);
    assert!((28.0..30.0).contains(&beside), "{beside}");
    review.cover.photo = review.numbers.photo;
    assert!((size(&review) - 34.0).abs() < 0.01);
    review.cover.title = "Unterwegs von Januar bis Dezember".into();
    let lines = size(&review);
    assert!((10.0..=16.0).contains(&lines), "{lines}");
}

#[test]
fn a_month_has_its_name_in_the_strip_of_its_first_page() {
    let review = sample(ReviewKind::Mixed);
    let dir = folder(&review);
    let text = |page| {
        let t = set(&review, &[page], 0, dir.path(), DPI, 0.0).unwrap();
        all_text(&t, 0)
    };
    assert!(text(ReviewPage::Photos(3, 0)).contains("September"));
    assert!(!text(ReviewPage::Photos(3, 1)).contains("September"));
    assert!(!text(ReviewPage::Photos(0, 0)).contains("Meer"));
}

#[test]
fn half_a_page_of_records_is_in_the_middle() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters = vec![ReviewChapter::default(); 1];
    let ends = |review: &Review| {
        let t = check_all(review);
        let last = texts(&t, review.pages().len() - 1);
        let left = last.iter().map(|(_, at)| at[0]).fold(f64::MAX, f64::min);
        (left, all_text(&t, review.pages().len() - 1))
    };
    let whole = review.closing.clone();
    review.closing.between = None;
    let (left, text) = ends(&review);
    assert!(left > 90.0 && !text.contains("Dazwischen"), "{left}");
    review.closing = whole;
    review.closing.most.clear();
    review.closing.others.clear();
    let (left, text) = ends(&review);
    assert!(left > 90.0 && !text.contains("Höhepunkte"), "{left}");
    // Thirteen months, if it begins in the middle of one.
    let between: &mut BetweenBars = review.closing.between.as_mut().unwrap();
    between.months.push(between.months[0].clone());
    ends(&review);
}

#[test]
fn many_rows_stay_on_the_page() {
    let mut review = sample(ReviewKind::Outdoor);
    let row = review.numbers.rows[0].clone();
    review.numbers.rows = vec![row; 12];
    let line = review.closing.most[0].clone();
    review.closing.most = vec![line; 10];
    let between = review.closing.between.as_mut().unwrap();
    between.months = [between.months.clone(), between.months.clone()].concat();
    check_all(&review);
}

#[test]
fn the_records_are_called_the_same_whatever_they_are() {
    let mut review = sample(ReviewKind::Outdoor);
    for sports in [true, false] {
        if !sports {
            review.closing.most.clear();
        }
        let dir = folder(&review);
        let t = set(&review, &[ReviewPage::Closing], 0, dir.path(), DPI, 0.0).unwrap();
        let text = all_text(&t, 0);
        assert!(text.contains("Höhepunkte") && !text.contains("Das Meiste"));
    }
}

#[test]
fn a_column_without_records_has_no_heading() {
    let mut review = sample(ReviewKind::Outdoor);
    for line in &mut review.closing.most {
        line.up = None;
    }
    let dir = folder(&review);
    let t = set(&review, &[ReviewPage::Closing], 0, dir.path(), DPI, 0.0).unwrap();
    let text = all_text(&t, 0);
    assert!(text.contains("Weiteste Tour") && !text.contains("Höhenmeter"));
}

#[test]
fn a_bare_chapter_is_in_the_middle_of_its_page() {
    let mut review = sample(ReviewKind::Outdoor);
    let spans = |review: &Review| {
        let page = ReviewPage::Opener(2);
        let dir = folder(review);
        let t = set(review, &[page], 0, dir.path(), DPI, 0.0).unwrap();
        check(&t, 0, page);
        texts(&t, 0)
            .into_iter()
            .map(|(_, at)| at)
            .collect::<Vec<_>>()
    };
    let [[left, top, right, bottom]] = spans(&review)[..] else {
        panic!("only a title");
    };
    assert!((left + right - 297.0).abs() < 1.0, "{left} {right}");
    assert!((top + bottom - 210.0).abs() < 5.0, "{top} {bottom}");
    // With a time and a way below it.
    review.chapters[2].when = "3. August".into();
    review.chapters[2].way = review.chapters[0].way.clone();
    let both = spans(&review);
    assert!(both.iter().all(|at| (at[0] + at[2] - 297.0).abs() < 1.0));
    assert!(both[0][1] < top - 10.0);
    // With a text it begins further up, on the left.
    review.chapters[2].text = "Zwei Tage am Fels.".into();
    assert!(spans(&review)[0][0] < 80.0);
}

#[test]
fn a_month_keeps_its_name_without_its_first_page() {
    let mut review = sample(ReviewKind::Mixed);
    review.chapters[3].pages[0].photos = vec![None; 3];
    let dir = folder(&review);
    let t = set(
        &review,
        &[ReviewPage::Photos(3, 1)],
        0,
        dir.path(),
        DPI,
        0.0,
    )
    .unwrap();
    assert!(all_text(&t, 0).contains("September"));
}

#[test]
fn the_name_of_a_peak_is_told_only_if_it_can_be_read() {
    let mut review = sample(ReviewKind::Outdoor);
    let mut told = |date: &str| {
        review.closing.others[0].1.date = date.into();
        let dir = folder(&review);
        let t = set(&review, &[ReviewPage::Closing], 0, dir.path(), DPI, 0.0).unwrap();
        check(&t, 0, ReviewPage::Closing);
        all_text(&t, 0)
    };
    let whole = "24. September, Südliche Hochspitz";
    assert!(told(whole).contains(whole));
    // Most of it is there.
    let long = told("24. September, Südöstliche Hintere Hochspitz am Langen Grat über dem See");
    assert!(long.contains("24. September, Südöstliche Hintere") && long.contains('…'));
    // One word is not enough.
    let word = "Überhochspitzenkammgratscharte".repeat(2);
    let useless = told(&format!("24. September, Südöstliche {word}"));
    assert!(useless.contains("24. September"));
    assert!(!useless.contains("September,") && !useless.contains('…'));
}

/// A page tells of its texts just what one sees there.
#[test]
fn a_text_that_is_cut_off_is_told() {
    let mut review = sample(ReviewKind::Mixed);
    let month = review.chapters.iter().position(|c| c.month).unwrap();
    let pages = [
        ReviewPage::Cover,
        ReviewPage::Opener(0),
        ReviewPage::Photos(0, 1),
        ReviewPage::Photos(month, 0),
    ];
    let told = |review: &Review| pages.map(|page| cut_off(review, page));
    let seen = |review: &Review| {
        let dir = folder(review);
        pages.map(|page| {
            let t = set(review, &[page], 0, dir.path(), DPI, 0.0).unwrap();
            all_text(&t, 0).matches('…').count()
        })
    };
    assert_eq!(told(&review), [CutOff::default(); 4]);
    assert_eq!(seen(&review), [0; 4]);

    // Long ones, and the longest that Base takes of a user, in the widest letters.
    for (chars, widest) in [(40, false), (80, true)] {
        let text = match widest {
            true => "W".repeat(chars),
            false => long(chars),
        };
        review.cover.title = text.clone();
        review.cover.below = text.clone();
        review.chapters[0].own_title = Some(text.clone());
        review.chapters[0].own_text = Some(text.repeat(if widest { 30 } else { 2 }));
        review.chapters[0].pages[1].own_place = Some(text.clone());
        review.chapters[month].own_title = Some(text);
        let (told, seen) = (told(&review), seen(&review));
        let count = |of: CutOff| {
            let all = [of.title, of.below, of.text, of.place];
            all.into_iter().filter(|cut| *cut).count()
        };
        assert_eq!(told.map(count), seen, "{told:?}");
        assert_eq!(told[3].title, seen[3] > 0);
        if widest {
            assert!(told[1].text && told[2].place && told[3].title);
        } else {
            assert_eq!(seen[..3], [0; 3]);
        }
    }
    // Neither has a text of the user.
    for page in [ReviewPage::Numbers, ReviewPage::Map, ReviewPage::Closing] {
        assert_eq!(cut_off(&review, page), CutOff::default());
    }
    // Nor has a page there is not.
    assert_eq!(cut_off(&review, ReviewPage::Opener(99)), CutOff::default());
}
