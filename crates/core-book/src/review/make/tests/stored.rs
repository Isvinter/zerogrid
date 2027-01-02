//! A review that is stored, and its list made into a book once more.

use serde_json::Value;

use super::*;
use crate::review::home::metres;
use crate::review::testing::{HOME, full};
use crate::review::{
    Extent, OutlineEdit, PhotoTold, PlaceKind, ReviewAgain, ReviewAsked, ReviewEdit, Reviews,
    StoredOutline, apply_outline, fingerprint,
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
    let (review, told, remarks) = produce_review(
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
    let finished = reviews.finish_with(id, &review, Some(&told), None, remarks);
    finished.unwrap();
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

/// A village at home, and one far from it.
struct Villages;

impl Ground for Villages {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        let village = |name: &str, north| Place {
            name: name.into(),
            kind: PlaceKind::Town,
            at: km(north),
            ele: None,
        };
        let villages = [village("Heimdorf", 1.0), village("Fernstadt", 170.0)];
        let mut near = Vec::from(villages);
        near.retain(|village| metres(at, village.at) <= within_m);
        near
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// Every number in it, wherever it stands.
fn numbers_in(json: &Value) -> Vec<f64> {
    match json {
        Value::Number(number) => number.as_f64().into_iter().collect(),
        Value::Array(all) => all.iter().flat_map(numbers_in).collect(),
        Value::Object(all) => all.values().flat_map(numbers_in).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn what_is_stored_to_change_a_review_says_nothing_of_home() {
    needs_ffmpeg!();
    let mut files = Files::of(full());
    files.ground = Box::new(Villages);
    let kind = ReviewKind::Mixed;
    let asked = ReviewAsked {
        order: order(kind),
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
    made(&files, &reviews, id, &Model::new());

    // There are days at home in it, and some that began there.
    let told = reviews.told(id).unwrap().unwrap();
    let days = || told.chapters.iter().flat_map(|chapter| &chapter.days);
    let is_at_home = |photo: &PhotoTold| {
        let mut photos = files.input.photos.iter();
        let photo = photos.find(|known| known.offer.id == photo.id).unwrap();
        photo.place.is_some_and(|at| metres(at, HOME) < 1_000.0)
    };
    let photos = days().flat_map(|day| &day.photos);
    assert!(photos.filter(|photo| is_at_home(photo)).count() > 10);
    let stored = std::fs::read_to_string(reviews.folder(id).join("told.json")).unwrap();
    assert!(stored.contains("Fernstadt") && !stored.contains("Heimdorf"));
    for place in days().flat_map(|day| &day.places) {
        assert!(metres(place.at, HOME) > 15_000.0);
    }
    // 15 km are more than a tenth of a degree.
    let numbers = numbers_in(&serde_json::from_str(&stored).unwrap());
    assert!(numbers.len() > 10);
    assert!(numbers.iter().all(|number| (number - HOME[0]).abs() > 0.13));

    // And it does for a change: the same book is there after it was taken back.
    let pdf = || {
        let review = reviews.review(id).unwrap();
        review_pdf(&review, &reviews.folder(id), Purpose::Screen).unwrap()
    };
    let first = pdf();
    let chapter = 0;
    for edit in [
        ReviewEdit::InsertPage {
            chapter,
            after: None,
        },
        ReviewEdit::ChapterTitle {
            chapter,
            title: Some("Mit Opa".into()),
        },
    ] {
        reviews.edit(id, edit, None, None).unwrap();
    }
    assert!(pdf() != first);
    while reviews.undo(id).unwrap().is_some() {}
    assert!(pdf() == first);
}
