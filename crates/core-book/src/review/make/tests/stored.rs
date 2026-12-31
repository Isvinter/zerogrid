//! A review that is stored, and its list made into a book once more.

use super::*;
use crate::review::{
    Extent, OutlineEdit, ReviewAgain, ReviewAsked, Reviews, StoredOutline, apply_outline,
    fingerprint,
};

fn made(files: &Files, reviews: &Reviews, id: Uuid, model: &Model) -> Review {
    let ReviewAgain::GoOn(asked, mut done) = reviews.begin_again(id).unwrap() else {
        panic!("there is a book already");
    };
    let keep = |done: &ReviewDone| {
        reviews.keep(id, done).unwrap();
        Ok(())
    };
    let run = ReviewRun {
        keep: &keep,
        ..to_the_end()
    };
    let list = reviews.outline(id).unwrap().outline;
    let (review, remarks) = produce_review(
        &asked.order,
        &list,
        &files.input,
        &*files.ground,
        &reviews.folder(id),
        &model.all(),
        &mut done,
        &run,
    )
    .unwrap();
    reviews.finish(id, &review, remarks).unwrap();
    review
}

#[test]
fn a_draft_of_a_finished_review_asks_no_model_for_its_photos_again() {
    needs_ffmpeg!();
    // So many photos of a day that not all of them stay.
    let mut files = Files::year(25);
    files.ground = Box::new(Hills);
    let kind = ReviewKind::Outdoor;
    let asked = ReviewAsked {
        order: ReviewOrder {
            extent: Extent::Short,
            ..order(kind)
        },
        tours: true,
        flights: true,
        folders: None,
    };
    let list = StoredOutline {
        outline: outlined(&files.input, kind),
        made_from: fingerprint(&files.input),
    };
    let reviews = Reviews::at(files.dir.path());
    let id = reviews.create(None, &asked, &list).unwrap();
    let model = Model::new();
    let review = made(&files, &reviews, id, &model);
    let pdf = |id| {
        let review = reviews.review(id).unwrap();
        review_pdf(&review, &reviews.folder(id), Purpose::Screen).unwrap()
    };
    let first = pdf(id);
    assert!(review.map.is_some());
    let copies = std::fs::read_dir(reviews.folder(id).join(PHOTOS)).unwrap();
    let copies = copies.count();
    assert_eq!(copies, reviews.review(id).unwrap().photos.len());
    let judged = model.asked()[0];
    assert!(copies < judged, "{copies} of {judged}");

    let draft = reviews.draft_of(id, &|_| false).unwrap();
    let again = Model::new();
    made(&files, &reviews, draft, &again);
    assert_eq!(again.asked()[0], 0);
    // The same list gives the same book.
    assert!(pdf(draft) == first);
    // And the first one stays as it is, whatever becomes of the other.
    let other = reviews.draft_of(id, &|_| false).unwrap();
    let change = |list: &mut StoredOutline| {
        let chapter = list.outline.chapters[0].id;
        let title = "Mit Opa".to_owned();
        let edit = OutlineEdit::Title { chapter, title };
        Ok(apply_outline(&mut list.outline, &files.input, edit))
    };
    reviews.change_outline(other, change).unwrap().unwrap();
    let changed = made(&files, &reviews, other, &Model::new());
    assert_eq!(changed.chapters[0].title, "Mit Opa");
    assert!(pdf(id) == first && pdf(other) != first);
}
