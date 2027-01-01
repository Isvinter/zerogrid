//! Whose a review is.

use super::*;

#[test]
fn a_review_belongs_to_its_account() {
    let place = Place::new();
    let ids = [place.finished(Some(ANNA)), place.draft(Some(ANNA))];
    let reviews = &place.reviews;
    assert_eq!(place.ids(Some(ANNA)), [ids[1], ids[0]]);
    assert!(reviews.list(Some(BEN)).is_empty() && reviews.list(None).is_empty());
    for id in ids {
        assert!(reviews.entry(id, Some(ANNA)).is_some());
        assert_eq!(reviews.entry(id, Some(BEN)), None);
        assert_eq!(reviews.entry(id, None), None);
    }
}

#[test]
fn reviews_without_an_account_move_over_once() {
    let place = Place::new();
    let ids = [place.finished(None), place.draft(None)];
    // Its state can be read, so it must not be lost from the list.
    cut(&place.of(ids[0], REVIEW));
    place.draft(Some(BEN));
    assert_eq!(place.reviews.claim(ANNA).unwrap(), 2);
    assert_eq!(place.reviews.claim(BEN).unwrap(), 0);
    assert_eq!(place.ids(Some(ANNA)), [ids[1], ids[0]]);
    assert_eq!(place.ids(Some(BEN)).len(), 1);
    let state = place.reviews.state(ids[0]).unwrap();
    assert_eq!((state.stage, state.asked), (FINISHED, asked()));
}

#[test]
fn removing_an_account_takes_only_its_reviews() {
    let place = Place::new();
    let mine = [place.finished(Some(ANNA)), place.draft(Some(ANNA))];
    let others = [place.finished(Some(BEN)), place.finished(None)];
    assert_eq!(place.reviews.delete_of(ANNA).unwrap(), 2);
    assert!(mine.iter().all(|id| !place.reviews.folder(*id).exists()));
    assert_eq!(place.ids(Some(BEN)), others[..1]);
    assert_eq!(place.ids(None), others[1..]);
}

#[test]
fn calendars_and_reviews_do_not_see_each_other() {
    let place = Place::new();
    let calendars = crate::calendar::Calendars::at(place.dir.path());
    let review = place.finished(None);
    assert!(calendars.list(None).is_empty());
    assert!(gone(calendars.state(review)) && gone(calendars.delete(review)));
    assert_eq!(calendars.claim(ANNA).unwrap(), 0);
    assert_eq!(calendars.delete_of(ANNA).unwrap(), 0);
    assert_eq!(place.ids(None), [review]);
}
