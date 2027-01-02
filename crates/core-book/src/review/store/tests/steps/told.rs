//! What a review is told from, and one that was stored without.

use super::*;
use crate::review::store::tests::crashed::Blocked;

/// Of a photo of another day, whose date and ride are below it then.
fn another_day() -> ReviewEdit {
    put(Photos(1, 1), of_day(8, 5, 4))
}

fn strip(review: &Review) -> [&str; 2] {
    let page = &review.chapters[1].pages[1];
    [&page.date, &page.values]
}

fn not_told<T>(result: Result<T, StoreError>) -> bool {
    is_refused(result, ReviewEditError::NotTold)
}

#[test]
fn a_review_without_it_gets_it_with_its_first_change() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = of_stage_three(&place);
    let first = place.now(id);
    let before = files(&reviews.folder(id));
    assert!(reviews.told(id).unwrap().is_none());
    let edit = || place.book(id).as_seen(another_day());
    assert!(not_told(reviews.edit(id, edit(), None, None)));
    assert!(files(&reviews.folder(id)) == before);

    let told = book().told;
    let now = reviews.edit(id, edit(), None, Some(whole(told.clone())));
    let now = now.unwrap();
    assert_eq!(strip(&now), ["5. August", "50 km"]);
    assert!(reviews.told(id).unwrap().unwrap() == told);
    // From now on it is there, and no other one counts.
    let mut other = told.clone();
    other.chapters[1].recorded.clear();
    let on = place.book(id).as_seen(put(Photos(1, 1), of_day(8, 4, 2)));
    let now = reviews.edit(id, on, None, Some(whole(other))).unwrap();
    assert_eq!(strip(&now), ["4. August", "40 km"]);
    assert!(reviews.told(id).unwrap().unwrap() == told);
    place.edit(id, title("Für Opa"));
    for _ in 0..3 {
        place.check(id);
        reviews.undo(id).unwrap().unwrap();
    }
    // Also without the numbers its pages got with the first change.
    assert!(place.now(id) == first && !place.can_undo(id));
    assert!(reviews.told(id).unwrap().is_some());
}

/// As long as nobody needs it: what it is told from may be away just then.
#[test]
fn a_change_that_tells_nothing_anew_needs_and_stores_none() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = of_stage_three(&place);
    let first = place.now(id);
    let edits = [title("Für Oma"), put(Cover, of_day(2, 20, 3))];
    for edit in edits {
        let edit = place.book(id).as_seen(edit);
        let now = reviews.edit(id, edit, None, None).unwrap();
        assert!(now == place.now(id) && now != first);
        assert!(!place.of(id, TOLD).exists());
    }
    for _ in 0..2 {
        assert!(reviews.undo(id).unwrap().is_some());
    }
    assert!(place.now(id) == first && !place.can_undo(id));
}

/// Else what was away for a moment would be missing for good.
#[test]
fn one_that_is_not_whole_is_used_and_not_stored() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = of_stage_three(&place);
    let mut told = book().told;
    told.chapters[1].recorded.clear();
    let in_part = ToldAnew {
        told,
        is_whole: false,
    };
    let edit = place.book(id).as_seen(another_day());
    let now = reviews.edit(id, edit, None, Some(in_part)).unwrap();
    assert_eq!(strip(&now), ["5. August", ""]);
    assert!(!place.of(id, TOLD).exists());
    // The next change tells all of it.
    let other = || place.book(id).as_seen(put(Photos(1, 1), of_day(8, 4, 2)));
    assert!(not_told(reviews.edit(id, other(), None, None)));
    let told = Some(whole(book().told));
    let now = reviews.edit(id, other(), None, told).unwrap();
    assert_eq!(strip(&now), ["4. August", "40 km"]);
    assert!(place.of(id, TOLD).exists());
}

#[test]
fn a_damaged_one_is_as_good_as_none_and_is_replaced() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    let told = reviews.told(id).unwrap().unwrap();
    assert!(told == book().told);
    cut(&place.of(id, TOLD));
    assert!(reviews.told(id).unwrap().is_none());
    assert_eq!(reviews.list(None)[0].unread, None);
    let edit = || place.book(id).as_seen(another_day());
    assert!(not_told(reviews.edit(id, edit(), None, None)));
    let changed = reviews.edit(id, edit(), None, Some(whole(told.clone())));
    assert_eq!(strip(&changed.unwrap()), ["5. August", "50 km"]);
    assert!(reviews.told(id).unwrap().unwrap() == told);
}

/// A newer Base knows more of it than this one could gather.
#[test]
fn one_of_a_newer_version_is_never_written_over() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    let file = place.of(id, TOLD);
    make_newer(&file);
    let newer = fs::read(&file).unwrap();
    assert!(reviews.told(id).unwrap().is_none());
    assert_eq!(reviews.list(None)[0].unread, None);
    for _ in 0..2 {
        let edit = || place.book(id).as_seen(another_day());
        assert!(not_told(reviews.edit(id, edit(), None, None)));
        let now = reviews
            .edit(id, edit(), None, Some(whole(book().told)))
            .unwrap();
        assert_eq!(strip(&now), ["5. August", "50 km"]);
        assert_eq!(fs::read(&file).unwrap(), newer);
        reviews.undo(id).unwrap().unwrap();
    }
    // Nor by a book that is made anew.
    fs::remove_file(place.of(id, REVIEW)).unwrap();
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    let Book { review, told, .. } = book();
    for told in [Some(&told), None] {
        let refused = reviews.finish_with(id, &review, told, None, Vec::new());
        assert!(matches!(refused, Err(StoreError::Newer)));
    }
    assert_eq!(fs::read(&file).unwrap(), newer);
    assert!(!place.of(id, REVIEW).exists());
}

/// It may be there again in a moment, and nothing is written over it.
#[test]
fn one_that_cannot_be_read_now_is_not_missing() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = of_stage_three(&place);
    // As a file without the right to read it, but also for root.
    fs::create_dir(place.of(id, TOLD)).unwrap();
    let first = place.now(id);
    assert!(is_io(reviews.told(id)));
    assert!(is_io(reviews.edit(id, title("x"), None, None)));
    assert!(is_io(reviews.edit(
        id,
        title("x"),
        None,
        Some(whole(book().told))
    )));
    assert!(place.now(id) == first && place.steps(id).is_empty());
}

#[test]
fn no_book_is_ever_there_without_it() {
    let Book { review, told, .. } = book();
    let list = Some(listed());
    for name in [TOLD, PROPOSAL, REVIEW, OUTLINE, STATE] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = run_of(&place, None, &review);
        let finish = || reviews.finish_with(id, &review, Some(&told), list.clone(), Vec::new());
        let blocked = Blocked::new(&place.of(id, name));
        assert!(is_io(finish()), "{name}");
        drop(blocked);
        let has_book = reviews.review(id).is_ok();
        assert_eq!(has_book, name == OUTLINE || name == STATE);
        assert!(!has_book || reviews.told(id).unwrap().is_some());
        // The next run ends as one that was never cut off.
        match reviews.begin_again(id).unwrap() {
            ReviewAgain::Made(there) => reviews.finish(id, &there, Vec::new()).unwrap(),
            ReviewAgain::GoOn(..) => finish().unwrap(),
        }
        assert!(reviews.told(id).unwrap().unwrap() == told);
        place.edit(id, another_day());
        place.check(id);
    }
}

/// Else a new book would tell of the days of another one.
#[test]
fn one_that_was_left_over_goes_with_a_book_that_has_none() {
    let place = Place::new();
    let id = changeable(&place, None);
    fs::remove_file(place.of(id, REVIEW)).unwrap();
    place.reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    place
        .reviews
        .finish(id, &book().review, Vec::new())
        .unwrap();
    assert!(place.reviews.told(id).unwrap().is_none());
    let edit = place.book(id).as_seen(another_day());
    assert!(not_told(place.reviews.edit(id, edit, None, None)));
}

/// A book that cannot be stored costs nothing: what could be taken back still can be, and
/// what cannot be read now may be there again in a moment.
#[test]
fn steps_stay_if_it_cannot_be_written() {
    let Book { review, told, .. } = book();
    for is_newer in [true, false] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = changeable(&place, None);
        place.edit(id, title("eins"));
        fs::remove_file(place.of(id, REVIEW)).unwrap();
        reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
        let file = place.of(id, TOLD);
        if is_newer {
            make_newer(&file);
        } else {
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
        }
        for told in [Some(&told), None] {
            let refused = reviews.finish_with(id, &review, told, None, Vec::new());
            assert_eq!(matches!(refused, Err(StoreError::Newer)), is_newer);
            assert_eq!(is_io(refused), !is_newer);
            assert_eq!(place.steps(id).len(), 1);
            assert!(file.exists() && !place.of(id, REVIEW).exists());
        }
    }
}
