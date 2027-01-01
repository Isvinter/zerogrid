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

/// On which pages a review has a photo.
fn printed(review: &Review) -> Vec<Uuid> {
    let chapters = review.chapters.iter().flat_map(|chapter| {
        let pages = chapter.pages.iter().flat_map(|page| &page.photos);
        pages.flatten().chain(&chapter.opener)
    });
    let others = review.cover.photo.iter().chain(&review.numbers.photo);
    chapters.chain(others).copied().collect()
}

#[test]
fn a_photo_that_is_taken_out_is_on_no_page() {
    needs_ffmpeg!();
    let files = Files::year(4);
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let (before, _) = made(&files, &outline);
    let gone = printed(&before);
    assert!(before.cover.photo.is_some() && before.numbers.photo.is_some());
    // All of these, one after the other, as the user does it.
    let days = outline.chapters.clone().into_iter().flat_map(|chapter| {
        let id = chapter.id;
        let day = move |day: crate::review::OutlineDay| (id, day);
        chapter.days.into_iter().map(day)
    });
    for (chapter, day) in days {
        for photo in day.photos.into_iter().filter(|photo| gone.contains(photo)) {
            let date = day.date;
            let at = At::Day { chapter, date };
            let on = false;
            let edit = OutlineEdit::Photo { at, photo, on };
            apply_outline(&mut outline, &files.input, edit).unwrap();
        }
    }
    let (after, remarks) = made(&files, &outline);
    let there = printed(&after);
    assert!(!there.is_empty() && !there.iter().any(|photo| gone.contains(photo)));
    assert!(!after.photos.keys().any(|photo| gone.contains(photo)));
    // Its tours and days are all there.
    assert_eq!(after.numbers.figures, before.numbers.figures);
    let when = |review: &Review| {
        // A month is only there with its photos.
        let chapters = review.chapters.iter().filter(|chapter| !chapter.month);
        let when = chapters.map(|chapter| (chapter.when.clone(), chapter.values.clone()));
        when.collect::<Vec<_>>()
    };
    assert_eq!(when(&after), when(&before));
    tells_nothing_private(&remarks);
}

#[test]
fn a_book_without_any_photo_of_a_day_is_made() {
    needs_ffmpeg!();
    let files = Files::year(2);
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let (before, _) = made(&files, &outline);
    let days = outline.chapters[2].days.iter();
    let photos = days.flat_map(|day| day.photos.clone());
    outline.without = photos.collect();
    let (after, _) = made(&files, &outline);
    let ride = &after.chapters[2];
    assert!(ride.pages.is_empty() && ride.opener.is_none());
    assert_eq!(
        (&ride.when, &ride.values),
        (&before.chapters[2].when, &before.chapters[2].values)
    );
}

/// What was copied and marked before is there, and is not taken from there.
#[test]
fn a_photo_taken_out_after_a_halt_does_not_come_back() {
    needs_ffmpeg!();
    let files = Files::year(4);
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let order = order(ReviewKind::Mixed);
    let mut done = ReviewDone::default();
    let run = to_the_end();
    let (before, _) = files
        .make("made", &order, &outline, &NOBODY, &mut done, &run)
        .unwrap();
    let gone = printed(&before);
    outline.without.extend(&gone);
    let (after, _) = files
        .make("made", &order, &outline, &NOBODY, &mut done, &run)
        .unwrap();
    assert!(!printed(&after).iter().any(|photo| gone.contains(photo)));
    assert!(!after.photos.keys().any(|photo| gone.contains(photo)));
}

/// The sights on them are not told of.
#[test]
fn a_photo_that_is_taken_out_is_in_no_text() {
    needs_ffmpeg!();
    let mut files = Files::year(4);
    for photo in &mut files.input.photos {
        if photo.offer.id.as_u128() / 10 == 30 {
            photo.words.push("Leuchtturm".into());
        }
    }
    let outline = outlined(&files.input, ReviewKind::Mixed);
    let told = |outline: &Outline| {
        let (model, mut done) = (Model::new(), ReviewDone::default());
        let (order, run) = (order(ReviewKind::Mixed), to_the_end());
        let made = files.make("made", &order, outline, &model.all(), &mut done, &run);
        made.unwrap();
        model.orders.take().concat()
    };
    assert!(told(&outline).contains("Leuchtturm"));
    let mut without = outline.clone();
    let gone = files.input.photos.iter().map(|photo| photo.offer.id);
    without
        .without
        .extend(gone.filter(|id| id.as_u128() / 10 == 30));
    let heard = told(&without);
    assert!(!heard.is_empty() && !heard.contains("Leuchtturm"));
}
