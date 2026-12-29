//! What a look at the photos of tours means for the faces on them.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::sync::Arc;

use photo_library::{Library, NewFace, Owner, Verdict};

use super::handover::{Files, Twins};
use super::*;
use crate::account::Accounts;
use crate::account::tests::ALEX;
use crate::books::tests::{GPX, Place, Quiet};
use crate::faces::commands::reads_tours;
use crate::faces::tests::print;
use crate::library::tests::{Folders, accounts_of, add_and_read, add_to_wait, read_all};

const MINE: Owner = None;

fn library(place: &Place) -> &Library {
    place.photos.library().unwrap()
}

/// The photos of tours whose content is known.
fn known(place: &Place, owner: Owner) -> HashSet<Uuid> {
    let prints = library(place).tour_prints(owner).unwrap();
    prints.into_keys().collect()
}

fn look(place: &Place, accounts: &Accounts) {
    read_tours(&place.app, accounts, &place.photos);
}

fn photos_of(place: &Place) -> Vec<Uuid> {
    let photos = place.app.tour_photos().unwrap().photos;
    photos.into_iter().map(|(photo, _)| photo.media).collect()
}

/// A confirmed face on this photo of a tour.
fn confirmed(place: &Place, owner: Owner, photo: Uuid) -> Uuid {
    let library = library(place);
    let content = library.tour_print(owner, photo).unwrap().unwrap().print;
    let face = NewFace {
        area: [0.1; 4],
        width_px: 80,
        score: 0.9,
        print: print(1),
        picture: Vec::new(),
    };
    let ids = library.put_faces(owner, &content, 1, &[face]).unwrap();
    let emma = library.person_named(owner, "Emma").unwrap();
    library
        .decide(owner, &[(ids[0], Verdict::Is(emma))])
        .unwrap();
    ids[0]
}

fn faces(place: &Place, owner: Owner) -> Vec<Uuid> {
    let faces = library(place).face_places(owner).unwrap();
    faces.into_iter().map(|face| face.id).collect()
}

#[test]
fn tours_are_read_without_a_folder_only_if_faces_are_searched() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    look(&place, &accounts);
    assert!(known(&place, MINE).is_empty());
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    assert_eq!(known(&place, MINE), photos_of(&place).into_iter().collect());
}

#[test]
fn a_photo_whose_file_is_not_here_keeps_its_faces() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    // It has no label either.
    fs::remove_file(place.app.photo_file(photo).unwrap()).unwrap();
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    assert!(known(&place, MINE).contains(&photo));
}

#[test]
fn a_deleted_photo_takes_its_faces_with_it() {
    // Also if no faces are searched any more, and with a folder of other photos.
    for with_folder in [false, true] {
        let (place, folders) = (Place::new(), Folders::new());
        let accounts = accounts_of(&place.app);
        library(&place).set_faces_on(MINE, true).unwrap();
        if with_folder {
            add_and_read(&place, &accounts, &folders.with("a", &["c.jpg"]));
        }
        look(&place, &accounts);
        let photo = photos_of(&place)[0];
        confirmed(&place, MINE, photo);
        library(&place).set_faces_on(MINE, false).unwrap();
        crate::media::delete_photo(&place.app, photo).unwrap();
        look(&place, &accounts);
        assert!(faces(&place, MINE).is_empty());
        assert!(!known(&place, MINE).contains(&photo));
        assert_eq!(known(&place, MINE).len(), 1);
    }
}

#[test]
fn a_start_forgets_what_was_deleted_also_if_no_faces_are_searched_any_more() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let library = library(&place);
    assert!(!reads_tours(library, MINE).unwrap());
    library.set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let content = library.tour_print(MINE, photo).unwrap().unwrap().print;
    let face = NewFace {
        area: [0.1; 4],
        width_px: 80,
        score: 0.9,
        print: print(1),
        picture: b"a face".to_vec(),
    };
    let ids = library.put_faces(MINE, &content, 1, &[face]).unwrap();
    let emma = library.person_named(MINE, "Emma").unwrap();
    let is_her = [(ids[0], Verdict::Is(emma))];
    library.decide(MINE, &is_her).unwrap();
    let picture = library.face_picture(MINE, ids[0]).unwrap().unwrap();
    library.set_faces_on(MINE, false).unwrap();
    // Base ended before it had looked.
    crate::media::delete_photo(&place.app, photo).unwrap();
    assert!(picture.exists());
    if reads_tours(library, MINE).unwrap() {
        look(&place, &accounts);
    }
    assert!(faces(&place, MINE).is_empty());
    assert!(!known(&place, MINE).contains(&photo));
    assert!(!picture.exists());
}

#[test]
fn a_deleted_tour_takes_the_faces_on_its_photos_with_it() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    confirmed(&place, MINE, photos_of(&place)[0]);
    crate::media::delete_tour(&place.app, place.tour).unwrap();
    look(&place, &accounts);
    assert!(faces(&place, MINE).is_empty() && known(&place, MINE).is_empty());
}

#[test]
fn what_is_only_absent_was_not_deleted() {
    let mut place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    let open = |name| App::open(&place.dir.join(name), Arc::new(Quiet)).unwrap();
    let (fresh, again) = (open("fresh.sqlite"), open("outdoor.sqlite"));
    // The tours are lost, or older than the photos: another device still has them.
    place.app = fresh;
    look(&place, &accounts);
    assert!(photos_of(&place).is_empty());
    assert_eq!(faces(&place, MINE), [face]);
    // The tour came back under its id.
    place.app = again;
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    let verdicts = library(&place).verdicts(MINE).unwrap();
    assert!(matches!(verdicts[&face][..], [Verdict::Is(_)]));
    // Only now it is deleted.
    crate::media::delete_photo(&place.app, photo).unwrap();
    look(&place, &accounts);
    assert!(faces(&place, MINE).is_empty());
}

#[test]
fn a_photo_that_moved_to_another_tour_keeps_its_faces() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    let other = place.app.import_gpx(GPX, None).unwrap()[0].id;
    let file = place.app.photo_file(photo).unwrap();
    place.app.add_photo_file(other, &file, 0).unwrap();
    crate::media::delete_photo(&place.app, photo).unwrap();
    // Whoever does not read the new one does not know that it is the same.
    let twins = Twins::of(&place.app, &accounts, &place.photos, MINE, &|| true);
    twins.hand_over(Files::Known).unwrap();
    assert_eq!(faces(&place, MINE), [face]);
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    assert!(!known(&place, MINE).contains(&photo));
}

#[test]
fn a_twin_that_comes_while_the_others_are_read_keeps_the_faces() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    let copy = place.dir.join("copy.jpg");
    fs::copy(place.app.photo_file(photo).unwrap(), &copy).unwrap();
    let other = place.app.import_gpx(GPX, None).unwrap()[0].id;
    crate::media::delete_photo(&place.app, photo).unwrap();
    let asked = Cell::new(0);
    let go_on = || {
        asked.set(asked.get() + 1);
        // The others are listed, and the first of them is about to be read.
        if asked.get() == 3 {
            place.app.add_photo_file(other, &copy, 0).unwrap();
        }
        true
    };
    let twins = Twins::of(&place.app, &accounts, &place.photos, MINE, &go_on);
    twins.hand_over(Files::Read).unwrap();
    assert_eq!(faces(&place, MINE), [face]);
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    assert!(!known(&place, MINE).contains(&photo));
}

#[test]
fn a_folder_that_waits_to_be_read_may_have_the_deleted_photo() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    let folder = folders.with("a", &[]);
    let file = place.app.photo_file(photo).unwrap();
    fs::copy(file, folder.join("moved.jpg")).unwrap();
    crate::media::delete_photo(&place.app, photo).unwrap();
    add_to_wait(&place, &accounts, &folder);
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    place.photos.stop();
    read_all(&place, &accounts);
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    assert!(!known(&place, MINE).contains(&photo));
}

#[cfg(unix)]
#[test]
fn a_photo_that_cannot_be_read_does_not_keep_the_deleted_ones() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    let photos = photos_of(&place);
    let broken = place.app.photo_file(photos[1]).unwrap();
    fs::set_permissions(&broken, PermissionsExt::from_mode(0o000)).unwrap();
    look(&place, &accounts);
    assert_eq!(known(&place, MINE), [photos[0]].into());
    confirmed(&place, MINE, photos[0]);
    crate::media::delete_photo(&place.app, photos[0]).unwrap();
    look(&place, &accounts);
    assert!(faces(&place, MINE).is_empty() && known(&place, MINE).is_empty());
}

#[test]
fn faces_that_wait_for_their_account_are_not_taken_for_deleted() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    library(&place).set_faces_on(MINE, true).unwrap();
    look(&place, &accounts);
    let photo = photos_of(&place)[0];
    let face = confirmed(&place, MINE, photo);
    // They could not be given to the account that has the tours now.
    let note = format!("{{\"claim_for\":\"{ALEX}\"}}");
    fs::write(place.dir.join("photos-pending.json"), note).unwrap();
    assert!(place.photos.are_meant_for_somebody());
    crate::media::delete_tour(&place.app, place.tour).unwrap();
    look(&place, &accounts);
    assert_eq!(faces(&place, MINE), [face]);
    assert_eq!(known(&place, MINE).len(), 2);
}

#[test]
fn what_is_of_another_scope_than_the_tours_is_left_alone() {
    let (place, accounts) = Place::signed_in("tours-scope");
    library(&place).set_faces_on(Some(ALEX), true).unwrap();
    look(&place, &accounts);
    let face = confirmed(&place, Some(ALEX), photos_of(&place)[0]);
    // The core has locked, and the page was not told yet: no tour is to be seen.
    place.app.lock().unwrap();
    look(&place, &accounts);
    assert_eq!(faces(&place, Some(ALEX)), [face]);
    fs::remove_dir_all(&place.dir).unwrap();
}
