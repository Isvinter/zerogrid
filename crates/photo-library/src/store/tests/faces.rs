//! Finding faces: what is still to be searched, and what is kept.

use super::people::{face, print};
use super::*;
use crate::Verdict::Is;
use crate::{NewFace, Taken};

fn at(area: [f32; 4]) -> NewFace {
    NewFace { area, ..face(0.0) }
}

#[test]
fn faces_are_searched_only_for_who_wants_it() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    assert!(!f.library.faces_on(None).unwrap());
    let put = |faces: &[NewFace]| f.library.put_faces(None, &[1; 32], 1, faces);
    assert!(put(&[face(0.1)]).unwrap().is_empty());
    let added = f.library.add_face(None, &[9; 32], &face(0.1));
    assert_eq!(added, Err(LibraryError::FacesOff));
    assert_eq!((f.pictures(), f.unsearched(None)), (0, vec![1]));
    f.library.set_faces_on(None, true).unwrap();
    f.library.set_faces_on(None, true).unwrap();
    assert!(f.library.faces_on(None).unwrap());
    assert!(!f.library.faces_on(USER).unwrap());
    assert_eq!(put(&[face(0.1)]).unwrap().len(), 1);
    // Turned off, everything is still there.
    f.library.set_faces_on(None, false).unwrap();
    assert!(!f.library.faces_on(None).unwrap());
    assert_eq!((f.faces(None).len(), f.pictures()), (1, 1));
}

#[test]
fn what_was_not_searched_comes_newest_first() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let root = f.root(None, a);
    let taken = |name, content, local_ms| NewFile {
        taken: Some(Taken {
            local_ms,
            day_only: false,
        }),
        ..write(&root, name, content)
    };
    let files = [
        taken("1", 1, 10),
        taken("2", 2, 30),
        write(&root, "3", 3),
        taken("4", 4, 20),
        taken("5", 5, 40),
        write(&root, "6", 6),
    ];
    f.library.put_files(None, a, &root, &files).unwrap();
    // 4 is in two tours too, 5 only there by now, 7 only in a tour: of that no
    // time is known here. 6 is nowhere to be read.
    for (media, content) in [(1, 4), (2, 4), (3, 5), (4, 7)] {
        f.tour(None, media, content);
    }
    f.gone(None, a, &["5", "6"]);
    f.tour(USER, 9, 9);
    assert_eq!(f.unsearched(None), [7, 5, 2, 4, 1, 3]);
    assert_eq!(f.unsearched(USER), [9]);
    f.search(None, 2, &[face(0.1)]);
    // Without a face it is searched all the same.
    f.search(None, 7, &[]);
    assert_eq!(f.unsearched(None), [5, 4, 1, 3]);
    assert_eq!(f.library.unsearched(None, 2).unwrap().len(), 6);
    f.library.put_faces(None, &[2; 32], 2, &[]).unwrap();
    assert_eq!(f.library.unsearched(None, 2).unwrap().len(), 5);
    assert_eq!(f.unsearched(None), [5, 4, 1, 3]);
}

#[test]
fn a_face_is_kept_as_it_was_found() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let root = f.root(None, a);
    let taken = Some(Taken {
        local_ms: 1234,
        day_only: false,
    });
    let files = [NewFile {
        taken,
        ..write(&root, "1", 1)
    }];
    f.library.put_files(None, a, &root, &files).unwrap();
    f.tour(None, 1, 2);
    let first = NewFace {
        area: [0.1, 0.2, 0.3, 0.4],
        width_px: 41,
        score: 0.61,
        print: print(7),
        picture: b"first".to_vec(),
    };
    let ids = f.search(None, 1, &[first.clone(), face(0.7)]);
    let of_tour = f.found(None, 2);
    let faces = f.faces(None);
    assert_eq!(f.ids(None), [ids[0], ids[1], of_tour]);
    assert_eq!((faces[0].photo, faces[0].area), ([1; 32], first.area));
    assert_eq!((faces[0].width_px, faces[0].score), (41, 0.61));
    assert_eq!(faces[0].print.to_bytes(), first.print.to_bytes());
    assert_eq!((faces[0].taken_ms, faces[2].taken_ms), (Some(1234), None));
    let picture = f.library.face_picture(None, ids[0]).unwrap().unwrap();
    assert!(picture.ends_with(format!("photo-faces/{}.jpg", ids[0])));
    assert_eq!(fs::read(picture).unwrap(), b"first");
    // Nothing is left of the way there.
    let new = f.dir.path().join("data/photo-faces/new");
    assert_eq!(fs::read_dir(new).unwrap().count(), 0);
}

#[test]
fn searched_again_a_face_stays_the_same() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let old = f.search(None, 1, &[face(0.1), face(0.5), face(0.8)]);
    let emma = f.named(None, "Emma");
    f.say(None, old[0], Is(emma));
    f.say(None, old[1], Is(emma));
    // The first moved a little, the second and the third are not found any more.
    let moved = NewFace {
        print: print(3),
        picture: b"newer".to_vec(),
        ..face(0.11)
    };
    let new = f.search(None, 1, &[face(0.3), moved]);
    assert_eq!(new[1], old[0]);
    assert!(!old.contains(&new[0]));
    // What the user said of a face is not lost with it.
    let mut left = f.ids(None);
    left.sort();
    let mut expected = vec![old[0], old[1], new[0]];
    expected.sort();
    assert_eq!((left, f.pictures()), (expected, 3));
    assert_eq!(f.said(None, old[0]), [Is(emma)]);
    let row = f.faces(None).into_iter().find(|face| face.id == old[0]);
    assert_eq!(row.unwrap().print.to_bytes(), print(3).to_bytes());
    let picture = f.library.face_picture(None, old[0]).unwrap().unwrap();
    assert_eq!(fs::read(picture).unwrap(), b"newer");
}

#[test]
fn the_same_face_overlaps_by_seven_tenths() {
    // Of two areas as large as each other, moved by `x`: (1 - x) / (1 + x).
    for (x, is_same) in [(0.17, true), (0.18, false)] {
        let f = Fixture::new();
        f.tour(None, 1, 1);
        let old = f.search(None, 1, &[at([0.0, 0.0, 0.5, 0.5])]);
        let new = f.search(None, 1, &[at([x / 2.0, 0.0, 0.5, 0.5])]);
        assert_eq!(old == new, is_same, "{x}");
    }
}

#[test]
fn of_two_that_fit_the_one_with_a_verdict_stays() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let (near, nearer) = (at([0.0, 0.0, 0.5, 0.5]), at([0.05, 0.0, 0.5, 0.5]));
    let old = f.search(None, 1, &[near, nearer]);
    f.say(None, old[0], Is(f.named(None, "Emma")));
    assert_eq!(f.search(None, 1, &[at([0.06, 0.0, 0.5, 0.5])]), [old[0]]);
    assert_eq!(f.ids(None), [old[0]]);
}

#[test]
fn nothing_is_kept_of_a_photo_that_went_meanwhile() {
    let f = Fixture::new();
    f.library.set_faces_on(None, true).unwrap();
    // Also if another owner has it.
    f.tour(USER, 1, 1);
    assert!(f.search(None, 1, &[face(0.1)]).is_empty());
    assert_eq!((f.rows("faces"), f.rows("face_reads")), (0, 0));
    assert_eq!(f.pictures(), 0);
}

#[test]
fn a_chosen_face_is_kept_without_its_photo() {
    let f = Fixture::new();
    f.library.set_faces_on(None, true).unwrap();
    let chosen = f.library.add_face(None, &[1; 32], &face(0.1)).unwrap();
    f.say(None, chosen, Is(f.named(None, "Emma")));
    // Chosen again it is the same.
    let again = f.library.add_face(None, &[1; 32], &face(0.11)).unwrap();
    assert_eq!((again, f.pictures()), (chosen, 1));
    // The photo comes into a folder: it was not searched, and the face is known.
    let a = f.folder(None, "a");
    f.put(None, a, &[("1", 1)]);
    assert_eq!(f.unsearched(None), [1]);
    assert_eq!(f.search(None, 1, &[face(0.6), face(0.1)])[1], chosen);
    assert_eq!(f.faces(None).len(), 2);
}

#[test]
fn an_owner_sees_no_face_and_no_person_of_another() {
    let f = Fixture::new();
    f.tour(USER, 1, 1);
    let theirs = f.found(USER, 1);
    let emma = f.named(USER, "Emma");
    f.say(USER, theirs, Is(emma));
    let not_found = Err(LibraryError::NotFound);
    for owner in [None, OTHER] {
        let lib = &f.library;
        assert!(f.faces(owner).is_empty() && f.names(owner).is_empty());
        assert!(lib.verdicts(owner).unwrap().is_empty());
        assert!(f.unsearched(owner).is_empty());
        assert_eq!(lib.face_picture(owner, theirs), Ok(None));
        let own = f.named(owner, "Oma");
        assert_eq!(lib.decide(owner, &[(theirs, Is(own))]), not_found);
        assert_eq!(lib.decide(owner, &[(theirs, Is(emma))]), not_found);
        assert_eq!(lib.undecide(owner, theirs), not_found);
        assert_eq!(lib.remove_person(owner, emma), not_found);
        let renamed = lib.rename_person(owner, emma, "Oma");
        assert_eq!(renamed, Err(LibraryError::NotFound));
        lib.forget_persons(owner).unwrap();
    }
    assert_eq!(f.said(USER, theirs), [Is(emma)]);
    assert_eq!(f.pictures(), 1);
    assert!(f.library.faces_on(USER).unwrap());
}

#[test]
fn a_picture_that_cannot_be_written_stores_nothing() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    f.library.set_faces_on(None, true).unwrap();
    fs::write(f.dir.path().join("data/photo-faces"), "in the way").unwrap();
    let put = f.library.put_faces(None, &[1; 32], 1, &[face(0.1)]);
    assert!(matches!(put, Err(LibraryError::Unwritable(_))));
    assert_eq!((f.faces(None).len(), f.unsearched(None)), (0, vec![1]));
}

#[test]
fn no_picture_is_left_of_what_was_not_stored() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    f.tour(None, 2, 2);
    let kept = f.found(None, 1);
    let db = Connection::open(f.dir.path().join("data").join(FILE)).unwrap();
    // The first face goes well, the second does not.
    db.execute_batch(
        "CREATE TRIGGER no BEFORE INSERT ON faces WHEN NEW.x > 0.5
         BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .unwrap();
    let put = |content: u8| {
        let faces = [face(0.1), face(0.7)];
        let put = f.library.put_faces(None, &[content; 32], 2, &faces);
        assert!(put.is_err());
    };
    put(2);
    assert_eq!((f.ids(None), f.pictures()), (vec![kept], 1));
    // One that was there before keeps its picture.
    put(1);
    assert_eq!((f.ids(None), f.pictures()), (vec![kept], 1));
    // Only the end fails.
    db.execute_batch(
        "DROP TRIGGER no;
         CREATE TABLE a (id INTEGER PRIMARY KEY);
         CREATE TABLE b (a REFERENCES a (id) DEFERRABLE INITIALLY DEFERRED);
         CREATE TRIGGER late AFTER INSERT ON faces BEGIN INSERT INTO b VALUES (7); END",
    )
    .unwrap();
    assert!(f.library.add_face(None, &[9; 32], &face(0.1)).is_err());
    assert_eq!((f.ids(None), f.pictures()), (vec![kept], 1));
}

#[test]
fn places_are_those_of_the_faces() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let root = f.root(None, a);
    let taken = Taken {
        local_ms: 50,
        day_only: false,
    };
    let file = NewFile {
        taken: Some(taken),
        ..write(&root, "1", 1)
    };
    f.library.put_files(None, a, &root, &[file]).unwrap();
    f.tour(None, 1, 2);
    f.tour(USER, 2, 3);
    for (owner, content) in [(None, 1), (None, 2), (USER, 3)] {
        f.found(owner, content);
    }
    for (owner, times) in [(None, vec![None, Some(50)]), (USER, vec![None])] {
        let mut places = f.library.face_places(owner).unwrap();
        let mut faces = f.faces(owner);
        places.sort_by_key(|place| place.id);
        faces.sort_by_key(|face| face.id);
        let of_place = places
            .iter()
            .map(|p| (p.id, p.photo, p.area, p.width_px, p.taken_ms));
        let of_face = faces
            .iter()
            .map(|p| (p.id, p.photo, p.area, p.width_px, p.taken_ms));
        assert!(of_place.eq(of_face));
        let mut found: Vec<_> = places.iter().map(|place| place.taken_ms).collect();
        found.sort();
        assert_eq!(found, times);
    }
    let shown = format!("{:?}", f.library.face_places(None).unwrap());
    assert!(
        !shown.contains("Some(") && !shown.contains("0.5"),
        "{shown}"
    );
}

#[test]
fn it_is_known_whether_anything_is_kept_of_people() {
    let f = Fixture::new();
    let has = |owner| f.library.has_people(owner).unwrap();
    f.tour(None, 1, 1);
    assert!(!has(None));
    f.library.set_faces_on(None, true).unwrap();
    assert!(has(None) && !has(USER));
    f.library.set_faces_on(None, false).unwrap();
    f.named(None, "Emma");
    assert!(has(None));
    f.tour(USER, 2, 1);
    f.found(USER, 1);
    assert!(has(USER));
    f.library.forget_persons(None).unwrap();
    assert!(!has(None) && has(USER));
}
