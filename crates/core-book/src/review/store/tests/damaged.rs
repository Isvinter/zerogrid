//! Files that cannot be read.

use super::*;

/// How a file is spoilt, and what it is then.
type Spoilt = (fn(&Path), Unread);

const SPOILT: [Spoilt; 2] = [(cut, Unread::Damaged), (make_newer, Unread::Newer)];

fn is_refused<T>(result: Result<T, StoreError>, why: Unread) -> bool {
    match result {
        Err(StoreError::Newer) => why == Unread::Newer,
        Err(StoreError::Damaged) => why == Unread::Damaged,
        _ => false,
    }
}

#[test]
fn a_damaged_review_is_listed_and_left_alone() {
    for (spoil, why) in SPOILT {
        let place = Place::new();
        place.finished(None);
        let id = place.finished(None);
        spoil(&place.of(id, REVIEW));
        let before = fs::read(place.of(id, REVIEW)).unwrap();
        let copies = place.copies(id);
        let reviews = &place.reviews;
        assert!(is_refused(reviews.review(id), why));
        assert!(is_refused(reviews.finish(id, &made(), Vec::new()), why));
        assert!(finished_already(reviews.change_outline(id, retitle)));
        assert!(is_refused(reviews.draft_of(id, &|_| true), why));
        // Nor by a run that was not over.
        reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
        assert!(is_refused(reviews.begin_again(id), why));
        assert!(is_refused(reviews.finish(id, &made(), Vec::new()), why));
        assert!(is_refused(reviews.change_outline(id, retitle), why));
        assert_eq!(fs::read(place.of(id, REVIEW)).unwrap(), before);
        assert_eq!(place.copies(id), copies);

        let list = reviews.list(None);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].id, list[0].unread), (id, Some(why)));
        assert_eq!((list[0].title.as_str(), list[0].pages), ("Geheimjahr", 0));
        assert!(list[0].state.is_some() && list[1].unread.is_none());
        assert!(reviews.list(Some(ANNA)).is_empty());
    }
}

#[test]
fn a_damaged_list_is_left_alone() {
    for (spoil, why) in SPOILT {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = place.run(None);
        let file = place.of(id, OUTLINE);
        spoil(&file);
        let before = fs::read(&file).unwrap();
        assert!(is_refused(reviews.outline(id), why));
        assert!(is_refused(reviews.change_outline(id, retitle), why));
        // Without a book it is all there is.
        assert_eq!(reviews.list(None)[0].unread, Some(why));
        assert_eq!(reviews.list(None)[0].kind, Some(ReviewKind::Outdoor));
        // The book does without.
        reviews.finish(id, &made(), Vec::new()).unwrap();
        assert_eq!(reviews.list(None)[0].unread, None);
        assert!(is_refused(reviews.draft_of(id, &|_| true), why));
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(names(&place.file("")).len(), 1);
    }
    let place = Place::new();
    let id = place.draft(None);
    fs::remove_file(place.of(id, OUTLINE)).unwrap();
    assert_eq!(place.reviews.list(None)[0].unread, Some(Unread::Damaged));
}

#[test]
fn a_damaged_proposal_is_left_alone_and_no_copy_goes() {
    for (spoil, why) in SPOILT {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = place.finished(None);
        let file = place.of(id, PROPOSAL);
        spoil(&file);
        let before = fs::read(&file).unwrap();
        assert_eq!(reviews.list(None)[0].unread, None);
        // Nobody knows what it names.
        place.pictures(id);
        let copies = place.copies(id);
        reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
        reviews.finish(id, &made(), Vec::new()).unwrap();
        assert_eq!(place.copies(id), copies);
        // Without the review it is all there is.
        fs::remove_file(place.of(id, REVIEW)).unwrap();
        reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
        assert!(is_refused(reviews.finish(id, &made(), Vec::new()), why));
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}

#[test]
fn a_review_that_lost_its_pages_is_damaged() {
    let place = Place::new();
    let id = place.finished(None);
    fs::remove_file(place.of(id, REVIEW)).unwrap();
    assert_eq!(place.reviews.list(None)[0].unread, Some(Unread::Damaged));
    // The list of a book must not change even now.
    assert!(finished_already(place.reviews.change_outline(id, retitle)));
}

#[test]
fn a_review_of_nobody_known_is_shown_to_all_and_left_alone() {
    let lose = |file: &Path| fs::remove_file(file).unwrap();
    let lost: Spoilt = (lose, Unread::Damaged);
    for (spoil, why) in SPOILT.into_iter().chain([lost]) {
        for new in [Place::finished, Place::draft] {
            let place = Place::new();
            let reviews = &place.reviews;
            let id = new(&place, Some(ANNA));
            spoil(&place.of(id, STATE));
            let before = files(&reviews.folder(id));
            for owner in [None, Some(ANNA), Some(BEN)] {
                let entry = reviews.entry(id, owner).unwrap();
                assert_eq!((&entry.state, entry.unread), (&None, Some(why)));
                // Nothing that is somebody else's.
                assert_eq!((entry.title.as_str(), &entry.cover), ("", &None));
                assert_eq!((entry.from, entry.to, entry.kind), (None, None, None));
                assert_eq!(entry.pages, 0);
            }
            assert_eq!(reviews.claim(BEN).unwrap(), 0);
            assert_eq!(reviews.delete_of(ANNA).unwrap(), 0);
            assert!(reviews.keep(id, &done()).is_err());
            assert!(reviews.set_stage(id, STOPPED, Vec::new()).is_err());
            assert!(reviews.finish(id, &made(), Vec::new()).is_err());
            assert!(reviews.change_outline(id, retitle).is_err());
            assert!(reviews.draft_of(id, &|_| true).is_err());
            assert_eq!(files(&reviews.folder(id)), before);
            // Only if the user wants it.
            reviews.delete(id).unwrap();
            assert_eq!(reviews.entry(id, None), None);
        }
    }
}
