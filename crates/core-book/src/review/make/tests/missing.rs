//! Photos that cannot be read, or are not there any more.

use super::*;

const TWO_GONE: &str = "2 Fotos fehlen oder lassen sich nicht lesen. Sie sind nicht im Rückblick.";

fn made(files: &Files, done: &mut ReviewDone) -> (Review, Vec<String>) {
    let kind = ReviewKind::Mixed;
    let outline = outlined(&files.input, kind);
    let run = to_the_end();
    let made = files.make("made", &order(kind), &outline, &NOBODY, done, &run);
    made.unwrap()
}

/// The photos of the days by bike.
fn by_bike(files: &Files) -> Vec<(Uuid, PathBuf)> {
    let photos = files.input.photos.iter().map(|photo| &photo.offer);
    let photos = photos.filter(|offer| (300..700).contains(&offer.id.as_u128()));
    photos.map(|offer| (offer.id, offer.file.clone())).collect()
}

#[test]
fn a_photo_that_is_gone_or_broken_is_left_out_and_told() {
    needs_ffmpeg!();
    let files = Files::year(3);
    let photos = by_bike(&files);
    std::fs::remove_file(&photos[0].1).unwrap();
    std::fs::write(&photos[4].1, "no picture").unwrap();
    let (review, remarks) = made(&files, &mut ReviewDone::default());
    for gone in [&photos[0], &photos[4]] {
        assert!(!review.photos.contains_key(&gone.0));
    }
    assert!(remarks.contains(&TWO_GONE.to_owned()), "{remarks:?}");
    tells_nothing_private(&remarks);
    assert!(files.pdf("made", &review).starts_with(b"%PDF"));
}

#[test]
fn photos_nobody_would_choose_are_not_missed() {
    needs_ffmpeg!();
    // Those at home are in no chapter.
    let files = Files::year(2);
    for photo in files
        .input
        .photos
        .iter()
        .filter(|p| p.offer.id.as_u128() > 900_000)
    {
        std::fs::remove_file(&photo.offer.file).unwrap();
    }
    let (_, remarks) = made(&files, &mut ReviewDone::default());
    assert!(
        !remarks.iter().any(|remark| remark.contains("fehl")),
        "{remarks:?}"
    );
}

#[test]
fn a_damaged_copy_is_made_again() {
    needs_ffmpeg!();
    let files = Files::year(2);
    let mut done = ReviewDone::default();
    let (whole, _) = made(&files, &mut done);
    let pdf = files.pdf("made", &whole);
    let kept = done.clone();
    let copy = |id: Uuid| files.folder("made").join(PHOTOS).join(format!("{id}.jpg"));
    for (id, _) in by_bike(&files) {
        let sound = std::fs::read(copy(id)).unwrap();
        std::fs::write(copy(id), &sound[..sound.len() / 2]).unwrap();
    }
    let (again, _) = made(&files, &mut done);
    assert_eq!((&again, &done), (&whole, &kept));
    assert!(files.pdf("made", &again) == pdf);

    // Without the photo it cannot be, and that is no reason to stop.
    let (id, file) = by_bike(&files).swap_remove(0);
    std::fs::write(copy(id), "half a photo").unwrap();
    std::fs::remove_file(file).unwrap();
    let (without, remarks) = made(&files, &mut done);
    assert!(!without.photos.contains_key(&id));
    let told = "1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Rückblick.";
    assert!(remarks.contains(&told.to_owned()), "{remarks:?}");
}

#[test]
fn with_the_folder_unplugged_there_is_a_review_without_photos() {
    let files = Files::year(3);
    for photo in &files.input.photos {
        std::fs::remove_file(&photo.offer.file).unwrap();
    }
    let (review, remarks) = made(&files, &mut ReviewDone::default());
    assert!(review.photos.is_empty() && review.cover.photo.is_none());
    // The journeys still have something to tell, the month has nothing.
    assert!(
        review
            .chapters
            .iter()
            .all(|c| !c.month && c.pages.is_empty())
    );
    let pages = review.pages();
    assert!(
        !pages
            .iter()
            .any(|page| matches!(page, ReviewPage::Photos(..)))
    );
    assert!(pages.contains(&ReviewPage::Opener(2)));
    assert!(remarks[0].starts_with("31 Fotos fehlen"), "{remarks:?}");
    tells_nothing_private(&remarks);
    assert!(files.pdf("made", &review).starts_with(b"%PDF"));
}

#[test]
fn a_folder_that_was_deleted_is_not_made_again() {
    needs_ffmpeg!();
    let files = Files::year(1);
    let dir = files.dir.path().join("deleted");
    let kind = ReviewKind::Outdoor;
    let outline = outlined(&files.input, kind);
    let mut done = ReviewDone::default();
    let run = to_the_end();
    let made = produce_review(
        &order(kind),
        &outline,
        &files.input,
        &NoGround,
        &dir,
        &NOBODY,
        &mut done,
        &run,
    );
    assert!(matches!(made, Err(Halt::Failed(_))));
    assert!(!dir.exists());
}
