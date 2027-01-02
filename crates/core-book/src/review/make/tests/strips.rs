//! The strips of a finished review, told once more from what is kept for that.

use super::*;
use crate::review::told::tell;
use crate::review::{ReviewTold, told_anew};

/// The strips as they would be told now.
fn told_again(review: &Review, told: &ReviewTold) -> Review {
    let mut review = review.clone();
    let pages = review
        .chapters
        .iter_mut()
        .flat_map(|chapter| &mut chapter.pages);
    for page in pages {
        (page.date, page.place, page.values) = Default::default();
    }
    for chapter in 0..review.chapters.len() {
        tell(&mut review, told, chapter, |_| true);
    }
    review
}

/// It proves that [`ReviewTold`] and its file lose nothing of what the strips were told from
/// when the review was made, and that [`told_anew`] gathers the same again. It does not prove
/// that they are right, as the same function tells both: that is in the tests of `placed`,
/// `values` and `told`, and in the random changes, which reckon the values another way.
#[test]
fn every_review_has_the_strips_it_is_told_from() {
    needs_ffmpeg!();
    let files = Files::year(5);
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let (review, _) = files.of_kind(kind, &NOBODY);
        let outline = outlined(&files.input, kind);
        let told = told_anew(&review, &outline, &files.input, &*files.ground);
        let told = told.unwrap().told;
        let stored = serde_json::to_string(&told).unwrap();
        let told: ReviewTold = serde_json::from_str(&stored).unwrap();
        let again = told_again(&review, &told);
        assert!(again == review, "{kind:?}");
        assert!(files.pdf("made", &again) == files.pdf("made", &review));
        // Nobody wrote a text, so each is the plain one.
        let plain: Vec<&str> = told.chapters.iter().map(|c| c.plain.as_str()).collect();
        let printed: Vec<&str> = review.chapters.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(plain, printed);
    }
}

/// A folder is not connected and a tour was deleted since the review was made.
#[test]
fn a_photo_that_is_away_keeps_its_day() {
    needs_ffmpeg!();
    let mut files = Files::year(3);
    let kind = ReviewKind::Mixed;
    let outline = outlined(&files.input, kind);
    let (review, _) = files.of_kind(kind, &NOBODY);
    let deleted = files.input.tours.remove(1).id;
    let input = &mut files.input;
    crate::review::edit::testing::unplug(input, |photo| {
        let id = photo.offer.id.as_u128();
        (6_000..7_000).contains(&id) || photo.from.recording() == Some(deleted)
    });
    let told = told_anew(&review, &outline, input, &NoGround);
    let told = told.unwrap().told;
    let again = told_again(&review, &told);
    let dates = |review: &Review| -> Vec<String> {
        let pages = review.chapters.iter().flat_map(|chapter| &chapter.pages);
        pages.map(|page| page.date.clone()).collect()
    };
    assert_eq!(dates(&again), dates(&review));
    // What was ridden on the day of the deleted tour counts nowhere any more.
    let km = |review: &Review| -> u32 {
        let pages = review.chapters.iter().flat_map(|chapter| &chapter.pages);
        let values = pages.filter_map(|page| page.values.split_once(" km"));
        values.map(|(km, _)| km.parse::<u32>().unwrap()).sum()
    };
    assert_eq!((km(&review), km(&again)), (240, 180));
}
