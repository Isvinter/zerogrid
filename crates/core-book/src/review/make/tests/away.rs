//! What is away for a while: a folder that is not connected, a tour that stands out, and one
//! without values.

use super::*;
use crate::review::edit::testing::{lose_values, stand_out, unplug};
use crate::review::{At, Away, OutlineEdit, ReviewPhoto, apply_outline, renewed};

fn made(files: &Files, folder: &str, outline: &Outline) -> (Review, Vec<String>) {
    let mut done = ReviewDone::default();
    let order = order(ReviewKind::Mixed);
    let model = Model::new();
    let run = to_the_end();
    let made = files.make(folder, &order, outline, &model.all(), &mut done, &run);
    made.unwrap()
}

/// The three days on ski.
fn on_ski(photo: &ReviewPhoto) -> bool {
    (6_000..7_000).contains(&photo.offer.id.as_u128())
}

/// A list with a day left out, and a title of the user for the days on ski.
fn changed(files: &Files) -> Outline {
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let ski = outline.chapters[0].id;
    for edit in [
        OutlineEdit::Title {
            chapter: ski,
            title: "Emmas Schnee".into(),
        },
        OutlineEdit::LeaveOut(At::Day {
            chapter: ski,
            date: date(2, 9),
        }),
    ] {
        apply_outline(&mut outline, &files.input, edit).unwrap();
    }
    outline
}

#[test]
fn the_book_is_as_if_it_were_not_there() {
    needs_ffmpeg!();
    let mut files = Files::year(2);
    files.ground = Box::new(Hills);
    let outline = changed(&files);
    unplug(&mut files.input, on_ski);
    // Two of the four by bike.
    stand_out(&mut files.input, 3);
    lose_values(&mut files.input, |id| id == 4);
    let (review, remarks) = made(&files, "away", &outline);
    let titles: Vec<&str> = review.chapters.iter().map(|c| &*c.title).collect();
    assert_eq!(titles.len(), 3, "{titles:?}");
    assert!(!titles.contains(&"Emmas Schnee"));
    let numbers: Vec<usize> = review.chapters.iter().map(|c| c.number).collect();
    assert_eq!(numbers, [2, 3, 4]);
    assert!(review.chapters.iter().all(|c| !c.when.is_empty()));
    assert!(files.pdf("away", &review).starts_with(b"%PDF"));
    tells_nothing_private(&remarks);

    files.input.away = Away::default();
    files.input.tours.retain(|tour| tour.id.as_u128() != 3);
    let without = renewed(&outline, &files.input, &order(ReviewKind::Mixed));
    let (mut wanted, _) = made(&files, "deleted", &without);
    for (chapter, number) in wanted.chapters.iter_mut().zip(numbers) {
        chapter.number = number;
    }
    assert!(review == wanted);
}

#[test]
fn of_nothing_but_what_is_away_there_is_a_book_without_a_chapter() {
    let mut files = Files::year(1);
    let outline = changed(&files);
    unplug(&mut files.input, |_| true);
    (3..=6).for_each(|id| drop(stand_out(&mut files.input, id)));
    let (review, _) = made(&files, "away", &outline);
    assert!(review.chapters.is_empty() && review.photos.is_empty());
    assert!(review.numbers.is_empty() && review.closing.is_empty());
    assert_eq!(review.pages(), [ReviewPage::Cover]);
}
