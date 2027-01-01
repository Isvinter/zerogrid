//! What the user left out, and what is not there any more.

use super::*;
use crate::review::{At, OutlineEdit, apply_outline};

fn made(files: &Files, outline: &Outline) -> (Review, Vec<String>) {
    let (mut done, run) = (ReviewDone::default(), to_the_end());
    let order = order(ReviewKind::Mixed);
    let made = files.make("made", &order, outline, &NOBODY, &mut done, &run);
    made.unwrap()
}

#[test]
fn what_is_left_out_is_on_no_page() {
    needs_ffmpeg!();
    let mut files = Files::year(2);
    files.ground = Box::new(Hills);
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let (before, _) = made(&files, &outline);
    assert_eq!(before.numbers.figures[0].0, "4");
    let ride = outline.chapters[2].id;
    let first = At::Day {
        chapter: ride,
        date: date(8, 3),
    };
    for edit in [
        OutlineEdit::LeaveOut(first),
        OutlineEdit::LeaveOutChapter {
            chapter: outline.chapters[0].id,
        },
    ] {
        apply_outline(&mut outline, &files.input, edit).unwrap();
    }
    let (after, remarks) = made(&files, &outline);
    assert_eq!(after.chapters.len(), before.chapters.len() - 1);
    assert_eq!(after.numbers.figures[0].0, "3");
    // The three days on ski are not told of as days without a recording.
    assert_ne!(before.numbers.unrecorded, after.numbers.unrecorded);
    let lines = |review: &Review| review.map.as_ref().unwrap().main.lines.len();
    assert!(lines(&after) < lines(&before));
    let ride = &after.chapters[1];
    assert!(ride.values.starts_with("3 Touren"), "{}", ride.values);
    assert!(ride.text.starts_with("Drei Tage"), "{}", ride.text);
    let gone =
        |id: &Uuid| (300..400).contains(&id.as_u128()) || (6_000..7_000).contains(&id.as_u128());
    assert!(before.photos.keys().any(gone) && !after.photos.keys().any(gone));
    tells_nothing_private(&remarks);
}

#[test]
fn what_was_deleted_since_the_list_is_on_no_page() {
    needs_ffmpeg!();
    let mut files = Files::year(1);
    let outline = outlined(&files.input, ReviewKind::Mixed);
    files.input.tours.remove(0);
    files
        .input
        .photos
        .retain(|photo| photo.offer.id.as_u128() != 300);
    let (review, _) = made(&files, &outline);
    let ride = &review.chapters[2];
    assert_eq!(ride.when, "4. – 6. August");
    assert!(ride.values.starts_with("3 Touren"), "{}", ride.values);
    assert!(ride.text.starts_with("Drei Tage"), "{}", ride.text);
}
