//! A new draft out of a finished review.

use std::cell::Cell;
use std::io;

use super::*;
use crate::model::Kind;
use crate::select::Judgement;

const ROOM: fn(u64) -> bool = |_| true;

/// As on a disk where a file has one name only.
fn no_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[test]
fn a_draft_has_the_list_and_the_copies_and_goes_its_own_way() {
    for linked in [true, false] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = place.run(Some(ANNA));
        reviews.change_outline(id, retitle).unwrap();
        let told = vec!["Gut".to_owned()];
        reviews.finish(id, &made(), told).unwrap();
        let before = files(&reviews.folder(id));
        let draft = match linked {
            true => reviews.draft_of(id, &ROOM),
            false => reviews.draft_with(id, &ROOM, &no_links),
        };
        let draft = draft.unwrap();
        assert_ne!(draft, id);
        assert_eq!(place.ids(Some(ANNA)), [draft, id]);
        let list = reviews.outline(id).unwrap();
        assert_eq!(reviews.outline(draft).unwrap(), list);
        let (old, new) = (reviews.state(id).unwrap(), reviews.state(draft).unwrap());
        assert_eq!((new.stage, new.owner), (ReviewStage::Draft, Some(ANNA)));
        assert!(new.asked == old.asked && new.created_ms >= old.created_ms);
        assert!(new.remarks.is_empty());
        // Only what a list has: no book, and no map.
        assert_eq!(names(&reviews.folder(draft)), [OUTLINE, PHOTOS, STATE]);
        let entry = reviews.entry(draft, Some(ANNA)).unwrap();
        assert_eq!((entry.unread, entry.pages), (None, 0));

        // Each goes its own way, also when the other is gone.
        let nothing = |list: &mut StoredOutline| {
            list.outline.chapters.clear();
            Ok(())
        };
        reviews.change_outline(draft, nothing).unwrap();
        assert!(files(&reviews.folder(id)) == before);
        reviews.delete(id).unwrap();
        for photo in kept().photos.keys() {
            let name = format!("{PHOTOS}/{photo}.jpg");
            assert_eq!(fs::read(place.of(draft, &name)).unwrap(), name.as_bytes());
        }
        assert_eq!(place.copies(draft).len(), kept().photos.len());
        reviews.finish(draft, &made(), Vec::new()).unwrap();
        assert_eq!(reviews.review(draft).unwrap().id, draft);
    }
}

#[cfg(unix)]
#[test]
fn a_draft_shares_its_photos_and_changes_none_of_them() {
    use std::os::unix::fs::MetadataExt;

    let place = Place::new();
    let id = place.finished(None);
    let draft = place.reviews.draft_of(id, &ROOM).unwrap();
    let photo = *kept().photos.keys().next().unwrap();
    let name = format!("{PHOTOS}/{photo}.jpg");
    let [old, new] = [id, draft].map(|id| place.of(id, &name));
    let inode = |file: &Path| fs::metadata(file).unwrap().ino();
    assert_eq!(inode(&old), inode(&new));
    // As a run writes it, should it be copied again.
    crate::picture::write_whole(&new, b"another").unwrap();
    assert_eq!(fs::read(&old).unwrap(), name.as_bytes());
}

#[test]
fn room_is_asked_for_only_if_photos_are_copied() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.finished(None);
    let asked = Cell::new(None);
    let none = |bytes| {
        asked.set(Some(bytes));
        false
    };
    let draft = reviews.draft_of(id, &none).unwrap();
    assert_eq!(asked.get(), None);
    reviews.delete(draft).unwrap();
    let refused = reviews.draft_with(id, &none, &no_links);
    assert!(matches!(refused, Err(StoreError::NoSpace)));
    let photos = kept().photos;
    let bytes = photos
        .keys()
        .map(|id| format!("{PHOTOS}/{id}.jpg").len() as u64);
    assert_eq!(asked.get(), Some(bytes.sum()));
    // Nothing is left of it.
    assert_eq!(names(&place.file("")), [id.to_string()]);
}

#[test]
fn a_draft_knows_what_a_model_said_of_the_photos_but_no_text() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.finished(None);
    let [unfit, refused, fit] = [71, 72, 73].map(Uuid::from_u128);
    let mark = |kind| Some(Judgement::new(8.0, kind));
    let mut kept = done();
    kept.photos.marks = BTreeMap::from([
        (unfit, mark(Kind::Unsuitable)),
        (refused, None),
        (fit, mark(Kind::People)),
    ]);
    reviews.keep(id, &kept).unwrap();
    let draft = reviews.draft_of(id, &ROOM).unwrap();
    let known = reviews.done(draft).unwrap();
    let photos = &known.photos;
    assert!(photos.is_out(unfit) && photos.is_out(refused) && !photos.is_out(fit));
    let expected = ReviewDone {
        photos: kept.photos.of_photos(),
        ..ReviewDone::default()
    };
    assert_eq!(known, expected);
}

#[test]
fn a_draft_does_without_what_a_run_makes_again() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.finished(None);
    // The model looks at the photos again, and a photo is copied again.
    reviews.keep(id, &done()).unwrap();
    cut(&place.of(id, DONE));
    let lost = *kept().photos.keys().next().unwrap();
    fs::remove_file(place.of(id, &format!("{PHOTOS}/{lost}.jpg"))).unwrap();
    let draft = reviews.draft_of(id, &ROOM).unwrap();
    assert_eq!(place.copies(draft), place.copies(id));
    let nothing = ReviewAgain::GoOn(asked(), Box::default());
    assert_eq!(reviews.begin_again(draft).unwrap(), nothing);
}

#[test]
fn there_is_no_draft_of_what_has_no_book() {
    let place = Place::new();
    let reviews = &place.reviews;
    assert!(gone(reviews.draft_of(place.draft(None), &ROOM)));
    assert!(gone(reviews.draft_of(place.run(None), &ROOM)));
    assert_eq!(place.ids(None).len(), 2);
}
