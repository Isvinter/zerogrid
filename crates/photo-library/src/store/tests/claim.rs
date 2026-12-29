//! Faces and persons of no account become those of the account.

use super::people::face;
use super::*;
use crate::Verdict::{Is, IsNot};

const ALEX: Uuid = Uuid::from_u128(1);

#[test]
fn an_account_takes_over_faces_and_persons() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let face = f.found(None, 1);
    let emma = f.named(None, "Emma");
    f.say(None, face, Is(emma));
    f.library.claim(ALEX).unwrap();
    f.library.claim(ALEX).unwrap();
    assert!(f.faces(None).is_empty() && f.names(None).is_empty());
    assert!(!f.library.faces_on(None).unwrap());
    assert!(f.library.faces_on(USER).unwrap());
    assert_eq!(f.said(USER, face), [Is(emma)]);
    assert!(f.unsearched(USER).is_empty());
    assert!(f.library.face_picture(USER, face).unwrap().is_some());
}

#[test]
fn persons_of_the_same_name_become_one() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    f.tour(USER, 2, 2);
    let (new, own) = (f.found(None, 1), f.found(USER, 2));
    let theirs = f.named(USER, "Emma");
    f.say(USER, own, Is(theirs));
    f.say(None, new, Is(f.named(None, "emma")));
    let (oma, nobody) = (
        f.named(None, "Oma"),
        f.library.person_ignored(None).unwrap(),
    );
    f.say(None, new, IsNot(oma));
    f.say(None, new, IsNot(nobody));
    let ignored = f.library.person_ignored(USER).unwrap();
    f.library.claim(ALEX).unwrap();
    let names = [Some("Emma".into()), Some("Oma".into()), None];
    let mut found = f.names(USER);
    found.sort_by_key(|name| (name.is_none(), name.clone()));
    assert_eq!(found, names);
    let said = f.said(USER, new);
    assert_eq!((said[0], said.len()), (Is(theirs), 3));
    assert!(said.contains(&IsNot(oma)) && said.contains(&IsNot(ignored)));
    assert_eq!(f.said(USER, own), [Is(theirs)]);
}

#[test]
fn of_the_same_photo_the_faces_of_the_account_count() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    f.tour(USER, 2, 1);
    // Both said something of the first, only one side of the second and the third;
    // the account did not find the fourth and the fifth.
    let own = f.search(USER, 1, &[face(0.0), face(0.2), face(0.4)]);
    let new = f.search(None, 1, &[0.01, 0.21, 0.41, 0.6, 0.8].map(face));
    let (emma, oma) = (f.named(USER, "Emma"), f.named(None, "Oma"));
    f.say(USER, own[0], IsNot(emma));
    f.say(USER, own[1], Is(emma));
    for at in [0, 2, 3] {
        f.say(None, new[at], Is(oma));
    }
    f.library.claim(ALEX).unwrap();
    assert_eq!(f.ids(USER), [own[0], own[1], own[2], new[3]]);
    assert_eq!(f.pictures(), 4);
    assert_eq!(f.said(USER, own[0]), [IsNot(emma)]);
    assert_eq!(f.said(USER, own[1]), [Is(emma)]);
    // Nothing the user said is lost where the account says nothing.
    assert_eq!(f.said(USER, own[2]), [Is(oma)]);
    assert_eq!(f.said(USER, new[3]), [Is(oma)]);
    assert_eq!((f.rows("face_reads"), f.rows("faces_on")), (1, 1));
}

#[test]
fn a_photo_only_searched_without_an_account_keeps_all_faces() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let new = f.search(None, 1, &[face(0.0), face(0.5)]);
    f.library.set_faces_on(USER, true).unwrap();
    let chosen = f.library.add_face(USER, &[1; 32], &face(0.01)).unwrap();
    f.say(USER, chosen, Is(f.named(USER, "Emma")));
    f.library.claim(ALEX).unwrap();
    let mut left = f.ids(USER);
    left.sort();
    let mut expected = vec![chosen, new[1]];
    expected.sort();
    assert_eq!((left, f.pictures()), (expected, 2));
    assert!(f.unsearched(USER).is_empty());
}
