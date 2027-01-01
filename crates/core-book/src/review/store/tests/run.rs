//! How the book of a list is made.

use super::*;

#[test]
fn a_run_goes_on_from_what_was_kept() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.draft(Some(ANNA));
    assert!(place.of(id, PHOTOS).is_dir());
    let nothing = ReviewAgain::GoOn(asked(), Box::default());
    assert_eq!(reviews.begin_again(id).unwrap(), nothing);
    assert!(gone(reviews.review(id)) && gone(reviews.proposal(id)));
    reviews.keep(id, &done()).unwrap();

    let gone_away = ReviewStage::Book(Progress::Unfinished(Why::ModelGone));
    let told = vec!["Weg".to_owned()];
    reviews.set_stage(id, gone_away, told.clone()).unwrap();
    let state = reviews.state(id).unwrap();
    assert_eq!((state.stage, state.remarks), (gone_away, told));

    // Its disk may be there again.
    let mut kept = done();
    kept.photos.unreadable.clear();
    let again = ReviewAgain::GoOn(asked(), Box::new(kept));
    assert_eq!(reviews.begin_again(id).unwrap(), again);

    let told = vec!["Gut".to_owned()];
    reviews.finish(id, &made(), told.clone()).unwrap();
    let state = reviews.state(id).unwrap();
    assert_eq!((state.stage, state.remarks), (FINISHED, told));
    assert_eq!((state.owner, state.asked), (Some(ANNA), asked()));
    assert!(finished_already(reviews.begin_again(id)));
}

#[test]
fn a_finished_review_has_its_id_its_proposal_and_its_list() {
    let place = Place::new();
    let id = place.finished(None);
    let expected = Review { id, ..kept() };
    assert!(place.reviews.review(id).unwrap() == expected);
    assert!(place.reviews.proposal(id).unwrap() == expected);
    assert_eq!(place.reviews.outline(id).unwrap(), listed());
}

#[test]
fn a_finished_review_is_not_made_again() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.finished(None);
    let first = reviews.review(id).unwrap();
    let mut other = made();
    other.cover.below = "Anders".to_owned();
    assert!(finished_already(reviews.finish(id, &other, Vec::new())));
    // The power went before the state was stored, and the run went on.
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    let there = ReviewAgain::Made(Box::new(first.clone()));
    assert!(reviews.begin_again(id).unwrap() == there);
    reviews.finish(id, &other, Vec::new()).unwrap();
    assert!(reviews.review(id).unwrap() == first);
    assert!(reviews.proposal(id).unwrap() == first);
    assert_eq!(reviews.state(id).unwrap().stage, FINISHED);
}

#[test]
fn only_the_pictures_of_the_review_stay() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.run(None);
    // What is no picture of a run is not touched.
    let others = ["photos/holiday.jpg", "map-of-oma.jpg"].map(|name| place.of(id, name));
    others.iter().for_each(|file| fs::write(file, "x").unwrap());
    reviews.finish(id, &made(), Vec::new()).unwrap();
    assert!(others.iter().all(|file| file.exists()));
    others
        .iter()
        .for_each(|file| fs::remove_file(file).unwrap());
    let is_as_named = || {
        let named: BTreeSet<Uuid> = kept().photos.into_keys().collect();
        assert_eq!(place.copies(id), named);
        let names = names(&reviews.folder(id)).into_iter();
        let reliefs: Vec<String> = names.filter(|name| name.starts_with("map-")).collect();
        assert_eq!(reliefs, ["map-1.jpg", "map-2.jpg"]);
    };
    is_as_named();
    // The program ended before they were gone: the next run does it.
    place.pictures(id);
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    reviews.finish(id, &made(), Vec::new()).unwrap();
    is_as_named();
}

#[test]
fn a_photo_named_anywhere_stays_with_its_copy() {
    let place = Place::new();
    let id = place.run(None);
    // A book for the family has no page for the numbers, but one may still be named.
    let mut review = made();
    review.order.kind = ReviewKind::Family;
    let beside = review.numbers.photo.unwrap();
    review.photos.get_mut(&beside).unwrap().months.clear();
    place.reviews.finish(id, &review, Vec::new()).unwrap();
    let stored = place.reviews.review(id).unwrap();
    assert!(stored.photos.contains_key(&beside));
    assert!(place.copies(id).contains(&beside));
}

#[test]
fn without_a_map_no_relief_stays() {
    let place = Place::new();
    let id = place.run(None);
    let review = Review {
        map: None,
        ..made()
    };
    place.reviews.finish(id, &review, Vec::new()).unwrap();
    let names = names(&place.reviews.folder(id));
    assert!(names.iter().all(|name| !name.starts_with("map-")));
}
