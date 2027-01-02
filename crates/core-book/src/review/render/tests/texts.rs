//! What Base is told of the texts on a page.

use super::writing::{all_text, long};
use super::*;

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

#[test]
fn the_title_of_a_chapter_is_where_it_is_said_to_be() {
    let mut review = sample(ReviewKind::Mixed);
    let month = review.chapters.iter().position(|c| c.month).unwrap();
    for (at, chapter) in review.chapters.iter_mut().enumerate() {
        chapter.own_title = Some(format!("Nummer{at}"));
    }
    let empty = |review: &mut Review, page: usize| {
        let on = &mut review.chapters[month].pages[page];
        on.photos.iter_mut().for_each(|photo| *photo = None);
    };
    let pages = review.chapters[month].pages.len();
    for without in 0..=pages {
        let dir = folder(&review);
        let t = whole(&review, dir.path(), Purpose::Screen).unwrap();
        for (number, page) in review.printed().into_iter().enumerate() {
            let is_there = all_text(&t, number).contains("Nummer");
            assert_eq!(is_there, review.has_title(page), "{page:?}");
        }
        let of_month = (0..pages).filter(|page| review.has_title(ReviewPage::Photos(month, *page)));
        let expected = if without < pages { without } else { 0 };
        assert_eq!(of_month.collect::<Vec<_>>(), [expected]);
        if without < pages {
            empty(&mut review, without);
        }
    }
    assert!(!review.has_title(ReviewPage::Opener(month)));
    assert!(!review.has_title(ReviewPage::Opener(99)) && !review.has_title(ReviewPage::Cover));
}
