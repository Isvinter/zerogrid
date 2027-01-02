//! Changes of a finished review that are stored, and how they are taken back.

mod added;
mod broken;
mod second;
mod told;

use super::*;
use crate::calendar::{FoundPhoto, NewPhoto};
use crate::picture::Crop;
use crate::picture::tests::needs_ffmpeg;
use crate::review::change::tests::random::{Dice, check};
use crate::review::change::tests::{Book, book_of};
use crate::review::told::testing::{known, of_day};
use crate::review::{MadeAs, ReviewEdit, ReviewEditError, ReviewTold, ToldAnew};
use ReviewPage::{Cover, Map, Photos};

/// As it comes from a run, with a map.
fn book() -> Book {
    let mut book = book_of(ReviewKind::Mixed);
    (book.review.id, book.review.map) = (Uuid::nil(), made().map);
    book
}

/// A finished [`book`] with its pictures. Each photo has its id for its content.
fn changeable(place: &Place, owner: Option<Uuid>) -> Uuid {
    let Book { review, told, .. } = book();
    let id = run_of(place, owner, &review);
    let finished = place
        .reviews
        .finish_with(id, &review, Some(&told), None, Vec::new());
    finished.unwrap();
    id
}

/// The same as it was stored before anything could be changed in it.
fn of_stage_three(place: &Place) -> Uuid {
    let Book { mut review, .. } = book();
    let pages = review.chapters.iter_mut().flat_map(|c| &mut c.pages);
    pages.for_each(|page| page.made_as = MadeAs::Unknown);
    let id = run_of(place, None, &review);
    place.reviews.finish(id, &review, Vec::new()).unwrap();
    id
}

/// What is there just before such a book is stored.
fn run_of(place: &Place, owner: Option<Uuid>, review: &Review) -> Uuid {
    let id = place.draft(owner);
    place.reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    for photo in review.photos.keys() {
        fs::write(copy_of(place, id, *photo), photo.to_string()).unwrap();
    }
    for relief in ["map-1.jpg", "map-2.jpg"] {
        fs::write(place.of(id, relief), relief).unwrap();
    }
    id
}

fn copy_of(place: &Place, id: Uuid, photo: Uuid) -> PathBuf {
    place.of(id, PHOTOS).join(format!("{photo}.jpg"))
}

/// One that was found, with its copy.
fn found(place: &Place, id: Uuid, number: u128) -> NewPhoto {
    let photo = Uuid::from_u128(number);
    found_as(place, id, photo, &photo.to_string(), &[])
}

/// With a copy like that of other photos.
fn found_as(place: &Place, id: Uuid, photo: Uuid, content: &str, also: &[Uuid]) -> NewPhoto {
    let known = CalendarPhoto {
        months: Vec::new(),
        ..known(8, 5, 1, 0)
    };
    NewPhoto::made_up(photo, also, known, &place.of(id, PHOTOS), content)
}

/// Gathered while nothing was away.
fn whole(told: ReviewTold) -> ToldAnew {
    let is_whole = true;
    ToldAnew { told, is_whole }
}

fn put(page: ReviewPage, with: Uuid) -> ReviewEdit {
    ReviewEdit::Photo {
        page,
        field: 0,
        with,
        seen: None,
    }
}

fn title(text: impl ToString) -> ReviewEdit {
    ReviewEdit::Title(text.to_string())
}

fn is_io<T>(result: Result<T, StoreError>) -> bool {
    matches!(result, Err(StoreError::Io(_)))
}

fn is_refused<T>(result: Result<T, StoreError>, why: ReviewEditError) -> bool {
    matches!(result, Err(StoreError::ReviewEdit(error)) if error == why)
}

impl Place {
    fn now(&self, id: Uuid) -> Review {
        self.reviews.review(id).unwrap()
    }

    fn book(&self, id: Uuid) -> Book {
        let told = self.reviews.told(id).unwrap();
        Book {
            review: self.now(id),
            proposed: self.reviews.proposal(id).unwrap(),
            told: told.unwrap_or_else(|| book().told),
        }
    }

    fn edit(&self, id: Uuid, edit: ReviewEdit) -> Review {
        self.send(id, edit, None).unwrap()
    }

    /// As a page does that shows the review as it is.
    fn send(
        &self,
        id: Uuid,
        edit: ReviewEdit,
        new: Option<NewPhoto>,
    ) -> Result<Review, StoreError> {
        let edit = Book {
            review: self.reviews.review(id)?,
            ..book()
        }
        .as_seen(edit);
        self.reviews.edit(id, edit, new.as_ref(), None)
    }

    /// Puts a found photo on a page.
    fn bring(&self, id: Uuid, page: ReviewPage, number: u128) -> Uuid {
        let new = found(self, id, number);
        let photo = new.id;
        self.send(id, put(page, photo), Some(new)).unwrap();
        photo
    }

    fn can_undo(&self, id: Uuid) -> bool {
        self.reviews.can_undo(id, &self.now(id))
    }

    /// The step files, the oldest first.
    fn steps(&self, id: Uuid) -> Vec<PathBuf> {
        let numbers = self.reviews.steps(id).unwrap().into_iter();
        numbers
            .map(|number| self.of(id, &format!("step-{number}.json")))
            .collect()
    }

    /// The review is whole, every photo of it and of its proposal has its copy, and its map
    /// the reliefs.
    fn check(&self, id: Uuid) {
        let book = self.book(id);
        check(&book);
        let copies = self.copies(id);
        let mut photos = book.review.photos.keys().chain(book.proposed.photos.keys());
        assert!(photos.all(|photo| copies.contains(photo)));
        for relief in ["map-1.jpg", "map-2.jpg"] {
            assert!(self.of(id, relief).exists());
        }
    }
}

#[test]
fn whatever_was_done_goes_back_one_by_one() {
    let place = Place::new();
    for seed in 0..25 {
        let id = changeable(&place, None);
        let mut dice = Dice::new(1_000_000 + seed);
        let first = place.now(id);
        let mut before = Vec::new();
        for step in 0..20 {
            let now = place.now(id);
            let new = (dice.below(4) == 0).then(|| found(&place, id, 5000 + dice.below(3) as u128));
            let book = place.book(id);
            let edit = match &new {
                Some(new) => book.as_seen(put(Photos(dice.below(3), 0), new.id)),
                None => dice.edit(&book),
            };
            match place.reviews.edit(id, edit, new.as_ref(), None) {
                Ok(changed) => assert!(changed == place.now(id)),
                Err(StoreError::ReviewEdit(_)) => assert!(now == place.now(id)),
                Err(error) => panic!("{seed}: {error}"),
            }
            drop(new);
            place.check(id);
            if now != place.now(id) {
                before.push(now);
            }
            // At times one goes back in between.
            if step % 7 == 6 {
                let back = place.reviews.undo(id).unwrap();
                assert!(back == before.pop(), "{seed}");
                place.check(id);
            }
        }
        while let Some(expected) = before.pop() {
            assert!(place.can_undo(id));
            // As after a restart.
            let reviews = Reviews::at(place.dir.path());
            assert!(reviews.undo(id).unwrap().unwrap() == expected, "{seed}");
            assert!(place.now(id) == expected);
            place.check(id);
        }
        assert!(place.now(id) == first && !place.can_undo(id));
        assert!(place.reviews.undo(id).unwrap().is_none());
        // Nothing of all that is left.
        assert_eq!(place.copies(id), first.photos.into_keys().collect());
        assert!(place.steps(id).is_empty());
    }
}

#[test]
fn a_change_that_changes_nothing_stores_nothing() {
    let place = Place::new();
    for id in [changeable(&place, None), of_stage_three(&place)] {
        let before = files(&place.reviews.folder(id));
        let now = place.now(id);
        let there = now.cover.photo.unwrap();
        let unchanged = [
            title(&now.cover.title),
            put(Cover, there),
            ReviewEdit::AsProposed { page: Photos(1, 1) },
            ReviewEdit::Hide {
                page: Map,
                hidden: false,
            },
        ];
        for edit in unchanged {
            let edit = place.book(id).as_seen(edit);
            let same = place.reviews.edit(id, edit, None, Some(whole(book().told)));
            assert!(same.unwrap() == now);
        }
        let nowhere = ReviewEdit::NextCut {
            chapter: 9,
            page: 0,
        };
        let refused = place
            .reviews
            .edit(id, nowhere, None, Some(whole(book().told)));
        assert!(is_refused(refused, ReviewEditError::NotHere));
        // Neither a step nor the numbers of its pages nor what it is told from.
        assert!(!place.can_undo(id));
        assert!(files(&place.reviews.folder(id)) == before);
    }
}

#[test]
fn only_the_last_fifty_are_kept_and_copies_as_long_as_one_needs_them() {
    let place = Place::new();
    let id = changeable(&place, None);
    let other = place.now(id).cover.photo.unwrap();
    let photo = place.bring(id, Cover, 5000);
    // The step before this one names it, the review does not any more.
    place.edit(id, put(Cover, other));
    assert!(!place.now(id).photos.contains_key(&photo));
    for number in 0..49 {
        assert!(copy_of(&place, id, photo).exists(), "{number}");
        place.edit(id, title(number));
    }
    assert_eq!(place.steps(id).len(), 50);
    assert!(copy_of(&place, id, photo).exists());
    place.edit(id, title("one more"));
    assert_eq!(place.steps(id).len(), 50);
    assert!(!copy_of(&place, id, photo).exists());
    let mut back = 0;
    while place.reviews.undo(id).unwrap().is_some() {
        place.check(id);
        back += 1;
    }
    assert_eq!(back, 50);
    assert_eq!(place.now(id).cover.title, book().review.cover.title);
}

/// A photo of a page that was removed, and all that stand nowhere.
#[test]
fn what_was_proposed_and_what_is_to_spare_keeps_its_copy() {
    let place = Place::new();
    let id = changeable(&place, None);
    let all = place.copies(id);
    for page in [1, 0] {
        let chapter = 0;
        place.edit(id, ReviewEdit::RemovePage { chapter, page });
    }
    let known: BTreeSet<Uuid> = place.now(id).photos.into_keys().collect();
    assert_eq!(known, all);
    for number in 0..60 {
        place.edit(id, title(number));
    }
    assert_eq!(place.copies(id), all);
    place.check(id);
}

#[test]
fn changes_at_the_same_time_are_all_kept() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    std::thread::scope(|scope| {
        for chapter in 0..3 {
            let place = &place;
            scope.spawn(move || {
                let reviews = Reviews::at(place.dir.path());
                let new = found(place, id, 6000 + chapter as u128);
                let edit = place.book(id).as_seen(put(Photos(chapter, 0), new.id));
                reviews.edit(id, edit, Some(&new), None).unwrap();
                let count = ReviewEdit::Count {
                    chapter,
                    page: 0,
                    count: 4,
                };
                reviews.edit(id, count, None, None).unwrap();
            });
        }
    });
    let now = place.now(id);
    for chapter in 0..3 {
        let photo = Uuid::from_u128(6000 + chapter as u128);
        assert_eq!(now.place_of(photo).unwrap().0, Photos(chapter, 0));
        assert_eq!(now.chapters[chapter].pages[0].photos.len(), 4);
    }
    place.check(id);
    while place.reviews.undo(id).unwrap().is_some() {}
    assert!(place.now(id) == first);
}

#[test]
fn only_a_finished_review_is_changed() {
    let place = Place::new();
    let reviews = &place.reviews;
    let photo = FoundPhoto {
        id: Uuid::from_u128(1),
        file: PathBuf::from("nowhere"),
        taken: None,
        faces: Vec::new(),
        also: Vec::new(),
    };
    for id in [place.draft(None), place.run(None)] {
        let before = files(&reviews.folder(id));
        let new = found(&place, id, 5000);
        assert!(gone(reviews.edit(
            id,
            title("x"),
            None,
            Some(whole(book().told))
        )));
        assert!(gone(reviews.edit(id, put(Cover, new.id), Some(&new), None)));
        drop(new);
        assert!(gone(reviews.undo(id)));
        assert!(!reviews.can_undo(id, &made()));
        assert!(gone(reviews.new_photo(id, &photo)));
        assert!(gone(reviews.copy(id, "x".into(), &|_| true)));
        assert!(files(&reviews.folder(id)) == before);
    }
    let id = changeable(&place, None);
    let new = found(&place, id, 5000);
    reviews.delete(id).unwrap();
    assert!(gone(reviews.edit(id, put(Cover, new.id), Some(&new), None)));
    assert!(gone(reviews.undo(id)) && gone(reviews.told(id)));
    assert!(gone(reviews.new_photo(id, &photo)));
    assert!(!reviews.folder(id).exists());
}

/// As if the file of a book was lost, and it is made once more.
#[test]
fn a_review_that_is_made_again_has_no_steps() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    place.edit(id, title("eins"));
    place.edit(id, title("zwei"));
    fs::remove_file(place.of(id, REVIEW)).unwrap();
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    assert_eq!(place.steps(id).len(), 2);
    let Book { review, told, .. } = book();
    let finished = reviews.finish_with(id, &review, Some(&told), None, Vec::new());
    finished.unwrap();
    assert!(place.steps(id).is_empty() && !place.can_undo(id));
    assert!(reviews.undo(id).unwrap().is_none());
    place.check(id);
}

#[cfg(unix)]
#[test]
fn only_the_user_may_read_what_is_stored_with_a_change() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    let id = changeable(&place, None);
    let old = of_stage_three(&place);
    place.edit(id, title("Für Oma"));
    let first = place
        .reviews
        .edit(old, title("x"), None, Some(whole(book().told)));
    first.unwrap();
    let copy = place.reviews.copy(id, "x".into(), &|_| true).unwrap();
    place.reviews.keep(copy, &done()).unwrap();
    for id in [id, old, copy] {
        let names = names(&place.reviews.folder(id));
        let json: Vec<String> = names.into_iter().filter(|n| n.ends_with(".json")).collect();
        assert!(json.contains(&TOLD.to_owned()), "{json:?}");
        for name in json {
            let mode = fs::metadata(place.of(id, &name)).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
        }
    }
}
