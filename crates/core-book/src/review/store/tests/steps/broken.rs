//! After a crash, and with files that cannot be read.

use super::*;
use crate::review::store::tests::crashed::Blocked;

/// What a change writes, in its order. The first change of a review that was stored without
/// what it is told from has the most of it.
#[test]
fn a_review_is_whole_wherever_its_first_change_ends() {
    let found_id = Uuid::from_u128(5000);
    let copy = format!("{PHOTOS}/{found_id}.jpg");
    let writes = [TOLD, &copy, "step-0.json", REVIEW];
    for (at, blocked) in writes.into_iter().enumerate() {
        let place = Place::new();
        let id = of_stage_three(&place);
        let first = place.now(id);
        let bring = || {
            let new = found(&place, id, 5000);
            let edit = place.book(id).as_seen(put(Photos(1, 1), new.id));
            let told = Some(whole(book().told));
            Reviews::at(place.dir.path()).edit(id, edit, Some(&new), told)
        };
        let in_the_way = Blocked::new(&place.of(id, blocked));
        // A copy gets its name from another file, and not over a folder.
        if blocked == copy {
            fs::create_dir_all(place.of(id, blocked).join("x")).unwrap();
        }
        assert!(bring().is_err(), "{blocked}");
        drop(in_the_way);
        if blocked == copy {
            fs::remove_dir_all(place.of(id, blocked)).unwrap();
        }
        let is_there = writes.map(|name| place.of(id, name).exists());
        assert_eq!(is_there, [0, 1, 2, 3].map(|write| write < at || write == 3));

        // It is as it was, and there is nothing to take back.
        assert!(place.now(id) == first && !place.can_undo(id), "{blocked}");
        assert!(place.reviews.undo(id).unwrap().is_none());
        let entry = place.reviews.list(None).remove(0);
        assert_eq!(entry.unread, None);
        // Another change does not care, and takes what is left over away.
        place
            .reviews
            .edit(id, title("eins"), None, Some(whole(book().told)))
            .unwrap();
        assert!(!place.copies(id).contains(&found_id), "{blocked}");
        place.check(id);
        assert!(place.reviews.undo(id).unwrap().unwrap() == first);
        // Nor does the same one, once more.
        let now = bring().unwrap();
        assert_eq!(now.place_of(found_id), Some((Photos(1, 1), 0)));
        assert_eq!(now.chapters[1].pages[1].date, "5. August");
        place.check(id);
        assert!(place.reviews.undo(id).unwrap().unwrap() == first);
        assert!(place.reviews.undo(id).unwrap().is_none());
        assert_eq!(place.copies(id), first.photos.keys().copied().collect());
    }
}

/// The program ends when a change is there, but what nobody needs any more is not gone.
#[test]
fn what_is_left_over_of_a_change_does_not_count() {
    let place = Place::new();
    let id = changeable(&place, None);
    let other = place.now(id).cover.photo.unwrap();
    let photo = place.bring(id, Cover, 5000);
    place.edit(id, put(Cover, other));
    for number in 0..48 {
        place.edit(id, title(number));
    }
    let before = files(&place.reviews.folder(id));
    place.edit(id, title("letzte"));
    place.edit(id, title("allerletzte"));
    let after = files(&place.reviews.folder(id));
    let gone = before.iter().filter(|(file, _)| !after.contains_key(*file));
    let gone: Vec<_> = gone.collect();
    // Two steps, one with the photo, and its copy.
    assert_eq!(gone.len(), 3);
    for (file, content) in &gone {
        fs::write(file, content).unwrap();
    }
    place.check(id);
    let mut back = Vec::new();
    while let Some(review) = Reviews::at(place.dir.path()).undo(id).unwrap() {
        place.check(id);
        back.push(review.cover.title);
    }
    // Two more than are promised, and they are as whole as the others.
    assert_eq!(back.len(), 52);
    assert_eq!((back[0].as_str(), back[51].as_str()), ("letzte", "2030"));
    assert!(!place.copies(id).contains(&photo));
    // Without going back the next change takes them away.
    for (file, content) in &after {
        fs::write(file, content).unwrap();
    }
    for (file, content) in gone {
        fs::write(file, content).unwrap();
    }
    place.edit(id, title("neu"));
    assert_eq!(place.steps(id).len(), 50);
    assert!(!place.copies(id).contains(&photo));
    place.check(id);
}

#[test]
fn a_crash_loses_at_most_the_last_step() {
    let place = Place::new();
    let id = changeable(&place, None);
    place.edit(id, title("eins"));
    let review = fs::read(place.of(id, REVIEW)).unwrap();
    place.edit(id, title("zwei"));
    // Between the step and the review: "zwei" never came.
    fs::write(place.of(id, REVIEW), &review).unwrap();
    assert_eq!(place.steps(id).len(), 2);
    assert!(place.can_undo(id));
    // The next change takes that place.
    place.edit(id, title("drei"));
    assert_eq!(place.steps(id).len(), 2);
    let titles = || place.reviews.undo(id).unwrap().map(|back| back.cover.title);
    assert_eq!(titles().as_deref(), Some("eins"));

    // While one was taken back: its file is still there.
    let step = fs::read(&place.steps(id)[0]).unwrap();
    assert_eq!(titles().as_deref(), Some("2030"));
    fs::write(place.of(id, "step-0.json"), step).unwrap();
    assert!(!place.can_undo(id));
    assert_eq!(titles(), None);
}

#[test]
fn what_was_taken_back_does_not_come_again() {
    let place = Place::new();
    let id = changeable(&place, None);
    place.edit(id, title("eins"));
    place.edit(id, title("zwei"));
    // The program ended after the step of a third change.
    let latest = place.of(id, "step-2.json");
    fs::copy(place.of(id, REVIEW), &latest).unwrap();
    // And again while "zwei" is taken back, here before the review is written: that step
    // has to be gone by then, or it would be "zwei" once more.
    let blocked = Blocked::new(&place.of(id, REVIEW));
    assert!(is_io(place.reviews.undo(id)));
    assert_eq!(place.now(id).cover.title, "zwei");
    assert!(!latest.exists() && place.steps(id).len() == 2);
    drop(blocked);
    let undo = || place.reviews.undo(id).unwrap().map(|back| back.cover.title);
    assert_eq!(undo().as_deref(), Some("eins"));
    assert_eq!(undo().as_deref(), Some("2030"));
    assert_eq!(undo(), None);
}

#[test]
fn a_damaged_step_takes_only_the_steps_with_it() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let id = changeable(&place, None);
        let other = place.now(id).cover.photo.unwrap();
        let photo = place.bring(id, Cover, 5000);
        place.edit(id, put(Cover, other));
        spoil(&place.steps(id)[1]);
        assert!(!place.can_undo(id));
        assert!(place.reviews.undo(id).unwrap().is_none());
        assert_eq!(place.reviews.list(None)[0].unread, None);
        // What comes from now on goes back.
        let now = place.now(id);
        place.edit(id, title("neu"));
        assert!(place.can_undo(id));
        // Nobody gets at the photo any more.
        assert!(!copy_of(&place, id, photo).exists());
        assert!(place.reviews.undo(id).unwrap().unwrap() == now);
        assert!(place.reviews.undo(id).unwrap().is_none());
        place.check(id);
    }
}

/// It can be changed as soon as the book is there, also before it is noted as finished.
#[test]
fn a_run_that_is_finished_late_leaves_what_the_steps_need() {
    let place = Place::new();
    let id = changeable(&place, None);
    place.reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    let other = place.now(id).cover.photo.unwrap();
    let photo = place.bring(id, Cover, 5000);
    place.edit(id, put(Cover, other));
    let changed = place.now(id);
    let ReviewAgain::Made(there) = place.reviews.begin_again(id).unwrap() else {
        panic!("it would be made again");
    };
    place.reviews.finish(id, &there, Vec::new()).unwrap();
    assert!(place.now(id) == changed);
    let back = place.reviews.undo(id).unwrap().unwrap();
    assert_eq!(back.cover.photo, Some(photo));
    place.check(id);
}

#[test]
fn without_its_proposal_a_review_can_be_changed_all_the_same() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let id = changeable(&place, None);
        spoil(&place.of(id, PROPOSAL));
        let before = files(&place.reviews.folder(id));
        // Nobody knows what it was, so it is not as if it had come back.
        for edit in [ReviewEdit::AsProposed { page: Cover }, title(" ")] {
            let refused = place.reviews.edit(id, edit, None, None);
            assert!(is_refused(refused, ReviewEditError::NoProposal));
        }
        assert!(files(&place.reviews.folder(id)) == before);
        let photo = place.bring(id, Photos(1, 1), 5000);
        assert!(place.now(id).place_of(photo).is_some());
        // Nobody knows what the proposal needs.
        place.reviews.undo(id).unwrap();
        assert!(copy_of(&place, id, photo).exists());
        let damaged = place.of(id, PROPOSAL);
        assert_eq!(fs::read(&damaged).unwrap(), before[&damaged]);
    }
}
