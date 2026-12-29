//! What a look at the photos of tours means for the faces on them.

use std::collections::HashSet;
use std::fs;

use photo_library::{Library, NewFace, Owner, Verdict};

use super::*;
use crate::account::Accounts;
use crate::account::tests::ALEX;
use crate::books::tests::Place;
use crate::faces::tests::print;
use crate::library::tests::{Folders, accounts_of, add_and_read};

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
