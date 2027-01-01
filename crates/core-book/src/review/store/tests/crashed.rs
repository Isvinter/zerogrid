//! The program ends in the middle of something.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::folders::{AWAY, NEW, part_of};

/// In the way of a file while it is there: it cannot be written.
pub(super) struct Blocked(PathBuf);

impl Blocked {
    pub fn new(file: &Path) -> Blocked {
        let part = part_of(file);
        fs::create_dir(&part).unwrap();
        Blocked(part)
    }
}

impl Drop for Blocked {
    fn drop(&mut self) {
        fs::remove_dir(&self.0).unwrap();
    }
}

#[test]
fn a_book_is_whole_wherever_finishing_ends() {
    let told = vec!["Gut".to_owned()];
    // Before each of the three files it writes, in their order.
    for (at, name) in [PROPOSAL, REVIEW, STATE].into_iter().enumerate() {
        let place = Place::new();
        let id = place.run(None);
        let copies = place.copies(id);
        let blocked = Blocked::new(&place.of(id, name));
        let ended = place.reviews.finish(id, &made(), told.clone());
        assert!(matches!(ended, Err(StoreError::Io(_))), "{name}");
        drop(blocked);

        let reviews = Reviews::at(place.dir.path());
        let entry = reviews.list(None).remove(0);
        assert_eq!(entry.unread, None, "{name}");
        assert_eq!(entry.state.unwrap().stage, STOPPED);
        assert_eq!(place.of(id, PROPOSAL).exists(), at > 0, "{name}");
        assert_eq!(place.of(id, REVIEW).exists(), at > 1, "{name}");
        match reviews.begin_again(id).unwrap() {
            // The run may choose others, so all are still there.
            ReviewAgain::GoOn(..) => assert!(at < 2 && place.copies(id) == copies),
            ReviewAgain::Made(there) => {
                assert!(at == 2 && *there == Review { id, ..kept() });
                let there: BTreeSet<Uuid> = there.photos.into_keys().collect();
                assert!(there.is_subset(&place.copies(id)));
            }
        }
        reviews.finish(id, &made(), told.clone()).unwrap();
        let expected = Review { id, ..kept() };
        assert!(reviews.review(id).unwrap() == expected);
        assert!(reviews.proposal(id).unwrap() == expected);
        let state = reviews.state(id).unwrap();
        assert_eq!((state.stage, &state.remarks), (FINISHED, &told));
        assert_eq!(place.copies(id), expected.photos.into_keys().collect());
    }
}

/// The list is no other before the book is there, else nobody would know that it changed.
#[test]
fn another_list_comes_with_its_book() {
    let told = vec!["Anders".to_owned()];
    let mut other = listed();
    retitle(&mut other).unwrap();
    for name in [PROPOSAL, REVIEW, OUTLINE, STATE] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = place.run(None);
        let finish = || reviews.finish_with(id, &made(), None, Some(other.clone()), told.clone());
        let blocked = Blocked::new(&place.of(id, name));
        assert!(matches!(finish(), Err(StoreError::Io(_))), "{name}");
        drop(blocked);
        let has_book = reviews.review(id).is_ok();
        assert_eq!(has_book, name == OUTLINE || name == STATE);
        let is_other = reviews.outline(id).unwrap() == other;
        assert_eq!(is_other, name == STATE, "{name}");
        finish().unwrap();
        assert_eq!(reviews.state(id).unwrap().remarks, told);
    }
    let place = Place::new();
    let id = place.run(None);
    let list = Some(other.clone());
    let reviews = &place.reviews;
    reviews.finish_with(id, &made(), None, list, told).unwrap();
    assert_eq!(reviews.outline(id).unwrap(), other);
}

#[test]
fn a_changed_list_is_the_old_or_the_new_one() {
    let place = Place::new();
    let id = place.draft(None);
    let blocked = Blocked::new(&place.of(id, OUTLINE));
    assert!(place.reviews.change_outline(id, retitle).is_err());
    drop(blocked);
    assert_eq!(place.reviews.outline(id).unwrap(), listed());
}

/// As a crash leaves it: the first so many of these files in a folder that is none yet.
pub(super) fn half_made(place: &Place, from: Uuid, names: &[&str]) {
    let half = place.file(&format!("{NEW}{}", Uuid::now_v7()));
    fs::create_dir_all(half.join(PHOTOS)).unwrap();
    for name in names {
        fs::copy(place.of(from, name), half.join(name)).unwrap();
    }
}

#[test]
fn half_a_draft_is_none() {
    let place = Place::new();
    let id = place.draft(Some(BEN));
    place.reviews.keep(id, &done()).unwrap();
    // Those of a draft out of another one; of a new one there is nothing done.
    let made = [OUTLINE, DONE, STATE];
    for count in 0..=made.len() {
        half_made(&place, id, &made[..count]);
        assert_eq!(names(&place.file("")).len(), 2);
        assert_eq!(place.ids(Some(BEN)), [id]);
        assert_eq!(place.reviews.delete_of(ANNA).unwrap(), 0);
        let reviews = Reviews::at(place.dir.path());
        assert_eq!(names(&place.file("")), [id.to_string()]);
        assert_eq!(reviews.done(id).unwrap(), done());
    }
}

#[test]
fn a_crash_while_photos_are_taken_along_leaves_only_the_first_review() {
    let place = Place::new();
    let id = place.finished(None);
    place.reviews.keep(id, &done()).unwrap();
    let before = files(&place.reviews.folder(id));
    let photos = kept().photos.len();
    let ends_at = |end: usize, room: bool| {
        let count = std::cell::Cell::new(0);
        let link = |from: &Path, to: &Path| {
            count.set(count.get() + 1);
            assert!(count.get() <= end, "the program ends");
            match room {
                true => fs::hard_link(from, to),
                false => Err(std::io::ErrorKind::Unsupported.into()),
            }
        };
        let has_room = |_| panic!("the program ends");
        let ended = catch_unwind(AssertUnwindSafe(|| {
            place.reviews.draft_with(id, &has_room, &link)
        }));
        assert!(ended.is_err());
        let left = names(&place.file(""));
        assert!(left.iter().any(|name| name.starts_with(NEW)), "{left:?}");
        assert_eq!(place.ids(None), [id]);
        Reviews::at(place.dir.path());
        assert_eq!(names(&place.file("")), [id.to_string()]);
        assert!(files(&place.reviews.folder(id)) == before);
    };
    for end in [0, 1, photos / 2, photos - 1] {
        ends_at(end, true);
    }
    // No link can be made, and it ends when room is asked for.
    ends_at(1, false);
}

#[test]
fn leftovers_are_cleared_away_and_nothing_else() {
    let place = Place::new();
    let id = place.draft(None);
    for name in [format!("{AWAY}{id}"), "Eigenes".to_owned()] {
        fs::create_dir(place.file(&name)).unwrap();
        fs::write(place.file(&name).join("x"), b"x").unwrap();
    }
    let reviews = Reviews::at(place.dir.path());
    let mut left = [id.to_string(), "Eigenes".to_owned()];
    left.sort();
    assert_eq!(names(&place.file("")), left);
    assert_eq!(reviews.list(None).len(), 1);
}
