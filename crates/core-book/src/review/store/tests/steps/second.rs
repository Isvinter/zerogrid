//! A second review out of one that was changed.

use std::cell::Cell;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::folders::NEW;
use crate::model::Kind;
use crate::review::store::tests::crashed::half_made;
use crate::select::Judgement;

const ROOM: fn(u64) -> bool = |_| true;
const PICTURES: [&str; 2] = ["map-1.jpg", "map-2.jpg"];

/// As on a disk where a file has one name only.
fn no_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

fn new_title() -> String {
    "Für Oma".to_owned()
}

/// Changed, with a photo that was found.
fn changed(place: &Place, owner: Option<Uuid>) -> Uuid {
    let id = changeable(place, owner);
    place.bring(id, Photos(1, 1), 5000);
    place.edit(id, title("Unser Jahr"));
    place.edit(
        id,
        ReviewEdit::InsertPage {
            chapter: 0,
            after: None,
        },
    );
    id
}

#[test]
fn a_copy_is_a_review_of_its_own() {
    for linked in [true, false] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = changed(&place, Some(ANNA));
        let before = files(&reviews.folder(id));
        let first = place.now(id);
        let copy = match linked {
            true => reviews.copy(id, new_title(), &ROOM),
            false => reviews.copy_with(id, new_title(), &ROOM, &no_links),
        };
        let copy = copy.unwrap();
        assert_ne!(copy, id);
        assert_eq!(place.ids(Some(ANNA)), [copy, id]);
        let mut expected = Review {
            id: copy,
            ..first.clone()
        };
        expected.cover.title = new_title();
        assert!(place.now(copy) == expected);
        let proposal = reviews.proposal(id).unwrap();
        let proposal = Review {
            id: copy,
            ..proposal
        };
        assert!(reviews.proposal(copy).unwrap() == proposal);
        assert!(reviews.told(copy).unwrap() == reviews.told(id).unwrap());
        assert_eq!(reviews.outline(copy).unwrap(), listed());
        // Nobody needs the photo of a step, and the steps stay behind.
        let named: BTreeSet<Uuid> = first.photos.keys().copied().collect();
        assert_eq!(place.copies(copy), named);
        let all = [
            &PICTURES[..],
            &[OUTLINE, PHOTOS, PROPOSAL, REVIEW, STATE, TOLD],
        ];
        assert_eq!(names(&reviews.folder(copy)), all.concat());
        assert!(reviews.undo(copy).unwrap().is_none());
        let (old, new) = (reviews.state(id).unwrap(), reviews.state(copy).unwrap());
        assert_eq!((new.stage, new.owner), (FINISHED, Some(ANNA)));
        assert!(new.asked == old.asked && new.created_ms >= old.created_ms);
        assert!(files(&reviews.folder(id)) == before);

        // Each goes its own way, also when the other is gone.
        place.edit(copy, ReviewEdit::Below("Von uns allen".into()));
        place.bring(copy, Cover, 5001);
        assert!(files(&reviews.folder(id)) == before);
        reviews.undo(copy).unwrap().unwrap();
        reviews.undo(copy).unwrap().unwrap();
        reviews.delete(id).unwrap();
        assert!(place.now(copy) == expected);
        place.check(copy);
        for photo in expected.photos.keys() {
            let there = fs::read(copy_of(&place, copy, *photo)).unwrap();
            assert_eq!(there, photo.to_string().into_bytes());
        }
        for relief in PICTURES {
            let there = fs::read(place.of(copy, relief)).unwrap();
            assert_eq!(there, relief.as_bytes());
        }
        let back = place.edit(copy, ReviewEdit::AsProposed { page: Photos(1, 1) });
        assert!(back.chapters[1].pages[1] == proposal.chapters[1].pages[1]);
        // And its list can become another book.
        let draft = reviews.draft_of(copy, &ROOM).unwrap();
        assert_eq!(reviews.outline(draft).unwrap(), listed());
    }
}

#[cfg(unix)]
#[test]
fn a_copy_shares_its_pictures_and_changes_none_of_them() {
    use std::os::unix::fs::MetadataExt;

    let place = Place::new();
    let id = changeable(&place, None);
    let copy = place.reviews.copy(id, new_title(), &ROOM).unwrap();
    let photo = place.now(id).cover.photo.unwrap();
    let inode = |file: PathBuf| fs::metadata(file).unwrap().ino();
    let inodes = |file: &dyn Fn(Uuid) -> PathBuf| [id, copy].map(|id| inode(file(id)));
    for shared in [
        inodes(&|id| copy_of(&place, id, photo)),
        inodes(&|id| place.of(id, PICTURES[0])),
    ] {
        assert_eq!(shared[0], shared[1]);
    }
    for own in [REVIEW, PROPOSAL, OUTLINE, TOLD, STATE] {
        let [old, new] = inodes(&|id| place.of(id, own));
        assert_ne!(old, new, "{own}");
    }
}

#[test]
fn a_title_without_a_letter_is_none() {
    let place = Place::new();
    let id = changed(&place, None);
    let copy = place.reviews.copy(id, " ".into(), &ROOM).unwrap();
    assert_eq!(place.now(copy).cover.title, "Unser Jahr");
}

#[test]
fn room_is_asked_for_once_and_only_if_pictures_are_copied() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    let asked = Cell::new(Vec::new());
    let none = |bytes| {
        let mut all = asked.take();
        all.push(bytes);
        asked.set(all);
        false
    };
    reviews.copy(id, new_title(), &none).unwrap();
    assert!(asked.take().is_empty());
    let before = files(&place.file(""));
    let refused = reviews.copy_with(id, new_title(), &none, &no_links);
    assert!(matches!(refused, Err(StoreError::NoSpace)));
    // Each of them has its name for its content here.
    let photos = place.now(id).photos;
    let bytes: u64 = photos.keys().map(|id| id.to_string().len() as u64).sum();
    let reliefs: u64 = PICTURES.map(|name| name.len() as u64).iter().sum();
    assert_eq!(asked.take(), [bytes + reliefs]);
    // Nothing is left of it.
    assert!(files(&place.file("")) == before);
}

#[test]
fn what_cannot_be_copied_is_told_and_leaves_nothing() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    let before = names(&place.file(""));
    let photo = copy_of(&place, id, place.now(id).cover.photo.unwrap());
    let content = fs::read(&photo).unwrap();
    fs::remove_file(&photo).unwrap();
    let lost = reviews.copy(id, new_title(), &ROOM);
    assert!(matches!(lost, Err(StoreError::Damaged)));
    fs::write(&photo, content).unwrap();
    cut(&place.of(id, REVIEW));
    let damaged = reviews.copy(id, new_title(), &ROOM);
    assert!(matches!(damaged, Err(StoreError::Damaged)));
    assert_eq!(names(&place.file("")), before);
}

/// The book does without them, and so does its copy.
#[test]
fn what_is_damaged_beside_the_book_is_so_in_the_copy() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let reviews = &place.reviews;
        let id = changeable(&place, None);
        reviews.keep(id, &done()).unwrap();
        let beside = [OUTLINE, TOLD, DONE];
        for name in beside.into_iter().chain([PROPOSAL]) {
            spoil(&place.of(id, name));
        }
        fs::remove_file(place.of(id, PICTURES[0])).unwrap();
        let copy = reviews.copy(id, new_title(), &ROOM).unwrap();
        for name in beside {
            let [old, new] = [id, copy].map(|id| fs::read(place.of(id, name)).unwrap());
            assert!(old == new, "{name}");
        }
        // That has the id of its review in it.
        assert!(gone(reviews.proposal(copy)));
        assert!(!place.of(copy, PICTURES[0]).exists());
        assert_eq!(reviews.entry(copy, None).unwrap().unread, None);
    }
    // And what is not there is not there.
    let place = Place::new();
    let id = of_stage_three(&place);
    let copy = place.reviews.copy(id, new_title(), &ROOM).unwrap();
    assert!(place.reviews.told(copy).unwrap().is_none());
    assert_eq!(place.reviews.done(copy).unwrap(), ReviewDone::default());
}

#[test]
fn a_copy_knows_what_was_kept_out() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, None);
    let [unfit, refused, fit] = [71, 72, 73].map(Uuid::from_u128);
    let mark = |kind| Some(Judgement::new(8.0, kind));
    let mut kept = done();
    kept.photos.marks = BTreeMap::from([
        (unfit, mark(Kind::Unsuitable)),
        (refused, None),
        (fit, mark(Kind::People)),
    ]);
    reviews.keep(id, &kept).unwrap();
    let copy = reviews.copy(id, new_title(), &ROOM).unwrap();
    let known = reviews.done(copy).unwrap();
    let photos = &known.photos;
    assert!(photos.is_out(unfit) && photos.is_out(refused) && !photos.is_out(fit));
    assert_eq!(known.photos, kept.photos.of_photos());
    assert!(known.texts.is_empty());
}

/// A draft is made of the list. What was changed in the book is not in it.
#[test]
fn a_draft_of_a_changed_review_has_its_list_only() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = changeable(&place, Some(ANNA));
    let first = reviews.draft_of(id, &ROOM).unwrap();
    let photo = place.bring(id, Photos(1, 0), 5000);
    place.edit(id, title("Unser Jahr"));
    let removed = ReviewEdit::RemovePage {
        chapter: 0,
        page: 0,
    };
    place.edit(id, removed);
    let draft = reviews.draft_of(id, &ROOM).unwrap();
    assert_eq!(reviews.outline(draft).unwrap(), listed());
    let names = |id| names(&reviews.folder(id));
    assert_eq!(names(draft), [OUTLINE, PHOTOS, STATE]);
    assert_eq!(names(draft), names(first));
    assert_eq!(place.copies(draft), place.copies(first));
    assert!(!place.copies(draft).contains(&photo));
    let entry = reviews.entry(draft, Some(ANNA)).unwrap();
    assert_eq!(entry.title, "Geheimjahr");
    // Made again it knows nothing of the changes of the other one.
    let Book { review, told, .. } = book();
    let finished = reviews.finish_with(draft, &review, Some(&told), None, Vec::new());
    finished.unwrap();
    assert!(!place.can_undo(draft) && place.can_undo(id));
}

#[test]
fn a_crash_while_copying_leaves_only_the_first_review() {
    let place = Place::new();
    let id = changed(&place, None);
    place.reviews.keep(id, &done()).unwrap();
    let before = files(&place.file(""));
    let is_as_before = || {
        assert_eq!(place.ids(None), [id]);
        Reviews::at(place.dir.path());
        assert!(files(&place.file("")) == before);
        assert_eq!(names(&place.file("")), [id.to_string()]);
    };
    let pictures = place.copies(id).len() + PICTURES.len();
    for end in [0, 1, pictures / 2, pictures - 1] {
        let count = Cell::new(0);
        let link = |from: &Path, to: &Path| {
            count.set(count.get() + 1);
            assert!(count.get() <= end, "the program ends");
            fs::hard_link(from, to)
        };
        let ended = catch_unwind(AssertUnwindSafe(|| {
            place.reviews.copy_with(id, new_title(), &ROOM, &link)
        }));
        assert!(ended.is_err());
        let left = names(&place.file(""));
        assert!(left.iter().any(|name| name.starts_with(NEW)), "{left:?}");
        is_as_before();
    }
    // Then come the files, one after the other.
    let made = [PROPOSAL, REVIEW, OUTLINE, TOLD, DONE, STATE];
    for count in 0..=made.len() {
        half_made(&place, id, &made[..count]);
        assert_eq!(names(&place.file("")).len(), 2);
        is_as_before();
    }
}
