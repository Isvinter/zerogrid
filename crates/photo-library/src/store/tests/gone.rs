//! What goes with a photo, a person or an account, and what stays.

use super::people::face;
use super::*;
use crate::Verdict::{Is, IsNot};

/// The contents 1 and 2 in a folder, both with a face; that on 1 is Emma's.
fn emma_on_1() -> (Fixture, Uuid, [Uuid; 2]) {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let root = f.root(None, a);
    let taken = Some(Taken {
        local_ms: 1234,
        day_only: false,
    });
    let files = [
        NewFile {
            taken,
            ..write(&root, "1", 1)
        },
        write(&root, "2", 2),
    ];
    f.library.put_files(None, a, &root, &files).unwrap();
    let faces = [f.found(None, 1), f.found(None, 2)];
    f.say(None, faces[0], Is(f.named(None, "Emma")));
    (f, a, faces)
}

#[test]
fn a_folder_that_goes_leaves_the_faces_with_a_verdict() {
    let (f, a, faces) = emma_on_1();
    f.library.remove_folder(None, a).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (vec![faces[0]], 1));
    assert_eq!(f.rows("face_reads"), 0);
    // Their time still counts for who is who.
    assert_eq!(f.faces(None)[0].taken_ms, Some(1234));
    let said = f.said(None, faces[0]);
    assert_eq!((said.len(), f.names(None).len()), (1, 1));

    // Back again both are searched, and Emma is known.
    let b = f.folder(None, "b");
    f.put(None, b, &[("1", 1), ("2", 2)]);
    assert_eq!(f.unsearched(None).len(), 2);
    assert_eq!(f.found(None, 1), faces[0]);
    assert_ne!(f.found(None, 2), faces[1]);
    assert_eq!(f.said(None, faces[0]), said);
}

#[test]
fn a_no_is_a_verdict_too() {
    let (f, a, faces) = emma_on_1();
    let oma = f.named(None, "Oma");
    f.say(None, faces[1], IsNot(oma));
    f.library.remove_folder(None, a).unwrap();
    assert_eq!(f.ids(None), faces);
}

#[test]
fn tidying_leaves_the_faces_with_a_verdict() {
    let (f, a, faces) = emma_on_1();
    f.gone(None, a, &["1", "2"]);
    // Only missing: nothing goes yet.
    assert_eq!((f.ids(None), f.pictures()), (faces.to_vec(), 2));
    assert_eq!(f.library.tidy(None).unwrap(), 2);
    assert_eq!((f.ids(None), f.pictures()), (vec![faces[0]], 1));
    assert_eq!(f.rows("face_reads"), 0);
}

#[test]
fn a_photo_that_is_still_somewhere_keeps_all_its_faces() {
    // In another folder.
    let (f, a, faces) = emma_on_1();
    let b = f.folder(None, "b");
    f.put(None, b, &[("copy 1", 1), ("copy 2", 2)]);
    f.library.remove_folder(None, a).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (faces.to_vec(), 2));
    // In a tour.
    f.tour(None, 1, 1);
    f.tour(None, 2, 2);
    f.library.remove_folder(None, b).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (faces.to_vec(), 2));
    assert!(f.unsearched(None).is_empty());
    // In that of another owner does not count.
    f.tour(USER, 3, 1);
    let deleted = [1, 2, 3].map(Uuid::from_u128).into();
    f.library.forget_tour_prints(None, &deleted).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (vec![], 0));
}

#[test]
fn a_deleted_tour_photo_takes_all_its_faces_with_it() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    // 1 only there, 2 in a second tour too, 3 in a folder too, there only missing.
    for (media, content) in [(1, 1), (2, 2), (3, 2), (4, 3)] {
        f.tour(None, media, content);
    }
    f.put(None, a, &[("3", 3)]);
    f.gone(None, a, &["3"]);
    let emma = f.named(None, "Emma");
    let faces = [1, 2, 3].map(|content| f.found(None, content));
    for face in faces {
        f.say(None, face, Is(emma));
    }
    // One that nobody knows.
    let other = [Uuid::from_u128(9)].into();
    f.library.forget_tour_prints(None, &other).unwrap();
    assert_eq!(f.ids(None), faces);
    let all_but_3 = [1, 2, 4].map(Uuid::from_u128).into();
    f.library.forget_tour_prints(None, &all_but_3).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (faces[1..].to_vec(), 2));
    assert_eq!((f.rows("verdicts"), f.rows("face_reads")), (2, 2));
    // The person stays, also without a face.
    let third = [Uuid::from_u128(3)].into();
    f.library.forget_tour_prints(None, &third).unwrap();
    f.library.tidy(None).unwrap();
    assert_eq!(f.ids(None), [faces[2]]);
    assert_eq!(f.names(None).len(), 1);
}

#[test]
fn a_tour_photo_with_new_content_was_not_deleted() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let faces = f.search(None, 1, &[face(0.1), face(0.5)]);
    f.say(None, faces[0], Is(f.named(None, "Emma")));
    // Read again without a change.
    f.tour(None, 1, 1);
    assert_eq!(f.ids(None), faces);
    f.tour(None, 1, 2);
    assert_eq!((f.ids(None), f.pictures()), (vec![faces[0]], 1));
    assert_eq!(f.unsearched(None), [2]);
}

#[test]
fn a_face_nothing_refers_to_any_more_goes() {
    let f = Fixture::new();
    f.library.set_faces_on(None, true).unwrap();
    let add = |content| {
        f.library
            .add_face(None, &[content; 32], &face(0.1))
            .unwrap()
    };
    let (emma, oma) = (f.named(None, "Emma"), f.named(None, "Oma"));
    let [only, both, no] = [1, 2, 3].map(add);
    f.say(None, only, Is(emma));
    f.say(None, both, Is(emma));
    f.say(None, both, IsNot(oma));
    f.say(None, no, IsNot(emma));
    f.library.remove_person(None, emma).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (vec![both], 1));
    f.library.undecide(None, both).unwrap();
    assert_eq!((f.ids(None), f.pictures()), (vec![], 0));
}

#[test]
fn forgetting_all_persons_leaves_nothing_and_turns_it_off() {
    let (f, a, _) = emma_on_1();
    f.label(None, 1, "Ein See.");
    f.library.person_ignored(None).unwrap();
    f.library.add_face(None, &[9; 32], &face(0.1)).unwrap();
    f.tour(USER, 1, 1);
    let theirs = f.found(USER, 1);
    f.library.forget_persons(None).unwrap();
    assert!(!f.library.faces_on(None).unwrap());
    assert!(f.faces(None).is_empty() && f.names(None).is_empty());
    assert!(f.library.verdicts(None).unwrap().is_empty());
    assert_eq!((f.ids(USER), f.pictures()), (vec![theirs], 1));
    // The photos stay as they are, and are all to be searched again.
    assert_eq!(f.library.folders(None).unwrap()[0].id, a);
    assert_eq!(f.sentence(None, 1).unwrap(), "Ein See.");
    assert_eq!(f.unsearched(None), [1, 2]);
    // A search that still ran stores nothing more.
    let late = f.library.put_faces(None, &[1; 32], 1, &[face(0.1)]);
    assert_eq!((late, f.pictures()), (Ok(vec![]), 1));
}

#[test]
fn an_account_that_goes_takes_its_persons_with_it() {
    let f = Fixture::new();
    for (owner, media) in [(USER, 1), (OTHER, 2)] {
        f.tour(owner, media, 1);
        let face = f.found(owner, 1);
        f.say(owner, face, Is(f.named(owner, "Emma")));
        f.library
            .add_face(owner, &[9; 32], &face_at_edge())
            .unwrap();
    }
    f.library.delete_of(USER.unwrap()).unwrap();
    assert!(!f.library.faces_on(USER).unwrap());
    assert_eq!((f.faces(OTHER).len(), f.pictures()), (2, 2));
    f.library.delete_of(OTHER.unwrap()).unwrap();
    for table in ["faces", "face_reads", "faces_on", "persons", "verdicts"] {
        assert_eq!(f.rows(table), 0, "{table}");
    }
    assert_eq!(f.pictures(), 0);
}

fn face_at_edge() -> crate::NewFace {
    face(0.9)
}

#[test]
fn what_a_crash_left_goes_at_the_next_start() {
    let (f, _, faces) = emma_on_1();
    let abandoned = f.library.add_face(None, &[9; 32], &face(0.1)).unwrap();
    let Fixture { dir, library } = f;
    drop(library);
    let pictures = dir.path().join("data/photo-faces");
    let left = pictures.join(format!("{}.jpg", Uuid::from_u128(5)));
    let half = pictures.join("new/half");
    let theirs = pictures.join("notes.txt");
    for file in [&left, &half, &theirs] {
        fs::write(file, "left").unwrap();
    }
    let library = Library::open(&dir.path().join("data")).unwrap();
    let f = Fixture { dir, library };
    assert_eq!(f.ids(None), faces);
    assert!(!left.exists() && !half.exists() && theirs.exists());
    let picture = |face| f.library.face_picture(None, face).unwrap();
    assert!(picture(faces[0]).is_some() && picture(faces[1]).is_some());
    assert_eq!(picture(abandoned), None);
    // A face without its picture is still a face.
    fs::remove_file(pictures.join(format!("{}.jpg", faces[0]))).unwrap();
    assert_eq!(picture(faces[0]), None);
    assert_eq!(f.faces(None).len(), 2);
}

#[test]
fn every_change_of_faces_and_persons_is_noticed_and_none_is_one_of_the_photos() {
    let f = Fixture::new();
    f.tour(USER, 1, 1);
    let photos = f.library.photo_changes();
    let mut last = f.library.changes();
    let mut changed = |what: &str| {
        let now = f.library.changes();
        assert_ne!(now, last, "{what}");
        last = now;
        f.faces(USER);
        f.names(USER);
        f.unsearched(USER);
        f.library.verdicts(USER).unwrap();
        f.library.faces_on(USER).unwrap();
        assert_eq!(f.library.changes(), now, "{what}");
        assert_eq!(f.library.photo_changes(), photos, "{what}");
    };
    let lib = &f.library;
    lib.set_faces_on(USER, true).unwrap();
    changed("on");
    lib.put_faces(USER, &[1; 32], 1, &[]).unwrap();
    changed("searched, nothing found");
    lib.add_face(USER, &[9; 32], &face(0.1)).unwrap();
    changed("chosen");
    lib.person_ignored(USER).unwrap();
    changed("who does not matter");
    let face = lib.put_faces(USER, &[1; 32], 1, &[face(0.1)]).unwrap()[0];
    changed("searched");
    let emma = f.named(USER, "Emma");
    changed("person");
    f.say(USER, face, Is(emma));
    changed("is");
    f.say(USER, face, IsNot(emma));
    changed("is not");
    lib.undecide(USER, face).unwrap();
    changed("undecided");
    let answer = crate::Answer {
        whom: crate::Whom::Named("Opa"),
        faces: &[face],
        others: &[],
        instead_of: None,
    };
    let (_, before) = lib.answer(USER, &answer).ok().unwrap();
    changed("answered");
    lib.take_back(USER, &before).unwrap();
    changed("taken back");
    let chosen = [([8; 32], super::people::face(0.1))];
    lib.add_person(USER, "Opa", &chosen).unwrap();
    changed("person added");
    lib.rename_person(USER, emma, "Oma").unwrap();
    changed("renamed");
    lib.remove_person(USER, emma).unwrap();
    changed("person gone");
    lib.set_faces_on(USER, false).unwrap();
    changed("off");
    lib.forget_persons(USER).unwrap();
    changed("forgotten");
    f.tour(USER, 2, 2);
    assert_ne!(lib.photo_changes(), photos);
}

/// Base starts again, without these pictures of faces.
fn restart_without(f: Fixture, faces: &[Uuid]) -> Fixture {
    let Fixture { dir, library } = f;
    drop(library);
    for face in faces {
        let picture = dir.path().join(format!("data/photo-faces/{face}.jpg"));
        fs::remove_file(picture).unwrap();
    }
    let library = Library::open(&dir.path().join("data")).unwrap();
    Fixture { dir, library }
}

#[test]
fn a_lost_picture_is_made_again() {
    let (f, _, faces) = emma_on_1();
    let said = f.said(None, faces[0]);
    let f = restart_without(f, &faces[..1]);
    assert_eq!((f.ids(None), f.unsearched(None)), (faces.to_vec(), vec![1]));
    assert_eq!(f.found(None, 1), faces[0]);
    let picture = |f: &Fixture, face| f.library.face_picture(None, face).unwrap();
    assert!(picture(&f, faces[0]).is_some());
    assert_eq!(f.said(None, faces[0]), said);

    // The whole folder, as after only the database came back from a backup.
    fs::remove_dir_all(f.dir.path().join("data/photo-faces")).unwrap();
    let f = restart_without(f, &[]);
    assert_eq!(f.unsearched(None), [1, 2]);
    assert_eq!([f.found(None, 1), f.found(None, 2)], faces);
    assert!(faces.iter().all(|face| picture(&f, *face).is_some()));
    let f = restart_without(f, &[]);
    assert!(f.unsearched(None).is_empty());
}

#[test]
fn a_lost_picture_is_not_looked_for_again_and_again() {
    // The face is not found any more, or without a picture.
    let empty = crate::NewFace {
        picture: Vec::new(),
        ..face(0.1)
    };
    for found in [vec![], vec![empty]] {
        let (f, _, faces) = emma_on_1();
        let f = restart_without(f, &faces[..1]);
        assert_eq!(f.unsearched(None), [1]);
        f.search(None, 1, &found);
        assert_eq!(f.library.face_picture(None, faces[0]), Ok(None));
        let f = restart_without(f, &[]);
        assert!(f.unsearched(None).is_empty());
        assert_eq!(f.ids(None), faces);
        // Found after all it gets one.
        f.found(None, 1);
        assert!(f.library.face_picture(None, faces[0]).unwrap().is_some());
    }
    // Its photo is nowhere any more.
    let (f, a, faces) = emma_on_1();
    f.library.remove_folder(None, a).unwrap();
    let f = restart_without(f, &faces[..1]);
    assert_eq!((f.ids(None), f.unsearched(None).len()), (vec![faces[0]], 0));
}

#[test]
fn pictures_that_cannot_be_listed_are_not_lost() {
    let (f, _, _) = emma_on_1();
    let pictures = f.dir.path().join("data/photo-faces");
    fs::rename(&pictures, f.dir.path().join("elsewhere")).unwrap();
    fs::write(&pictures, "in the way").unwrap();
    let f = restart_without(f, &[]);
    assert!(f.unsearched(None).is_empty());
}
