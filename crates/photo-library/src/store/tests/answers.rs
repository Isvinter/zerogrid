//! Answers of the user to a whole group or a question, and taking them back.

use std::collections::HashMap;

use super::people::face;
use super::*;
use crate::Verdict::{Is, IsNot};
use crate::{Answer, Before, Verdict, Whom};

type Said = HashMap<Uuid, Vec<Verdict>>;

const NOT_FOUND: LibraryError = LibraryError::NotFound;

fn named<'a>(name: &'a str, faces: &'a [Uuid], others: &'a [Uuid]) -> Answer<'a> {
    Answer {
        whom: Whom::Named(name),
        faces,
        others,
        instead_of: None,
    }
}

impl Fixture {
    fn answer(&self, answer: &Answer) -> (Uuid, Before) {
        self.library.answer(None, answer).ok().unwrap()
    }

    fn refused(&self, answer: &Answer) -> LibraryError {
        self.library.answer(None, answer).err().unwrap()
    }

    fn all_said(&self) -> Said {
        self.library.verdicts(None).unwrap()
    }

    /// Five faces on one photo of a tour.
    fn five(&self) -> [Uuid; 5] {
        self.tour(None, 1, 1);
        let faces = [0.0, 0.2, 0.4, 0.6, 0.8].map(face);
        self.search(None, 1, &faces).try_into().unwrap()
    }
}

#[test]
fn a_group_gets_a_name_and_who_was_taken_out_does_not() {
    let f = Fixture::new();
    let [a, b, c, d, _] = f.five();
    let (emma, _) = f.answer(&named(" Emma ", &[a, b, b], &[c, b]));
    assert_eq!(f.names(None), [Some("Emma".into())]);
    let all = Said::from([
        (a, vec![Is(emma)]),
        (b, vec![Is(emma)]),
        (c, vec![IsNot(emma)]),
    ]);
    assert_eq!(f.all_said(), all);
    // The same person again, however it is typed.
    assert_eq!(f.answer(&named("emma", &[d], &[])).0, emma);
    assert_eq!(f.names(None).len(), 1);
}

#[test]
fn who_is_somebody_else_is_not_who_was_asked_about() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let emma = f.named(None, "Emma");
    f.say(None, a, Is(emma));
    let other = |name, faces: &[Uuid]| {
        let answer = Answer {
            whom: Whom::Named(name),
            faces,
            others: &[],
            instead_of: Some(emma),
        };
        f.answer(&answer).0
    };
    let oma = other("Oma", &[a]);
    assert_eq!(f.said(None, a), [Is(oma), IsNot(emma)]);
    // Typed by mistake: it is Emma after all.
    assert_eq!(other("Emma", &[b]), emma);
    assert_eq!(f.said(None, b), [Is(emma)]);
}

#[test]
fn whom_it_was_asked_about_may_be_gone_by_now() {
    let f = Fixture::new();
    let [a, ..] = f.five();
    let theirs = f.named(USER, "Opa");
    for gone in [Uuid::from_u128(77), theirs] {
        let answer = Answer {
            whom: Whom::Named("Oma"),
            faces: &[a],
            others: &[],
            instead_of: Some(gone),
        };
        let (oma, _) = f.answer(&answer);
        assert_eq!(f.said(None, a), [Is(oma)]);
    }
    assert_eq!(f.rows("verdicts"), 1);
}

#[test]
fn who_does_not_matter_is_said_in_one_go_too() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let answer = Answer {
        whom: Whom::Ignored,
        faces: &[a],
        others: &[b],
        instead_of: None,
    };
    let (ignored, _) = f.answer(&answer);
    assert_eq!(f.library.person_ignored(None), Ok(ignored));
    assert_eq!(f.said(None, a), [Is(ignored)]);
    assert_eq!(f.said(None, b), [IsNot(ignored)]);
}

#[test]
fn faces_that_are_gone_are_left_out() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    f.tour(USER, 9, 9);
    let theirs = f.found(USER, 9);
    let gone = Uuid::from_u128(77);
    let (emma, _) = f.answer(&named("Emma", &[gone, a, theirs], &[theirs, b, gone]));
    let all = Said::from([(a, vec![Is(emma)]), (b, vec![IsNot(emma)])]);
    assert_eq!(f.all_said(), all);
    assert_eq!(f.rows("verdicts"), 2);
    // With none left there is nobody to be made.
    assert_eq!(f.refused(&named("Oma", &[gone, theirs], &[a])), NOT_FOUND);
    assert_eq!(f.refused(&named("Oma", &[], &[])), NOT_FOUND);
    let ignored = Answer {
        whom: Whom::Ignored,
        faces: &[gone],
        others: &[a],
        instead_of: None,
    };
    assert_eq!(f.refused(&ignored), NOT_FOUND);
    assert_eq!(f.refused(&named(" ", &[a], &[])), LibraryError::BadName);
    assert_eq!((f.names(None).len(), f.all_said()), (1, all));
}

#[test]
fn a_question_is_answered_with_yes_or_no() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let emma = f.named(None, "Emma");
    fn known<'a>(person: Uuid, faces: &'a [Uuid], others: &'a [Uuid]) -> Answer<'a> {
        Answer {
            whom: Whom::Known(person),
            ..named("", faces, others)
        }
    }
    assert_eq!(f.answer(&known(emma, &[a], &[])).0, emma);
    assert_eq!(f.answer(&known(emma, &[], &[b])).0, emma);
    let all = Said::from([(a, vec![Is(emma)]), (b, vec![IsNot(emma)])]);
    assert_eq!(f.all_said(), all);
    let theirs = f.named(USER, "Emma");
    for nobody in [theirs, Uuid::from_u128(77)] {
        assert_eq!(f.refused(&known(nobody, &[a], &[])), NOT_FOUND);
        assert_eq!(f.refused(&known(nobody, &[], &[a])), NOT_FOUND);
    }
    let gone = [Uuid::from_u128(77)];
    assert_eq!(f.refused(&known(emma, &gone, &[])), NOT_FOUND);
    assert_eq!(f.refused(&known(emma, &[], &gone)), NOT_FOUND);
    assert_eq!(f.all_said(), all);
}

#[test]
fn an_answer_that_fails_leaves_nothing() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let db = Connection::open(f.dir.path().join("data").join(FILE)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER no BEFORE INSERT ON verdicts WHEN NEW.is_them = 0
         BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .unwrap();
    let refused = f.refused(&named("Emma", &[a], &[b]));
    assert!(matches!(refused, LibraryError::Database { .. }));
    assert!(f.names(None).is_empty() && f.all_said().is_empty());
}

#[test]
fn an_answer_can_be_taken_back() {
    let f = Fixture::new();
    let [a, b, c, d, e] = f.five();
    let (emma, oma) = (f.named(None, "Emma"), f.named(None, "Oma"));
    for (face, said) in [
        (a, Is(oma)),
        (a, IsNot(emma)),
        (b, IsNot(emma)),
        (d, Is(emma)),
        (e, Is(oma)),
    ] {
        f.say(None, face, said);
    }
    let before = f.all_said();
    let answer = Answer {
        whom: Whom::Named("Emma"),
        faces: &[a, b, c],
        others: &[d],
        instead_of: Some(oma),
    };
    let (_, back) = f.answer(&answer);
    assert_ne!(f.all_said(), before);
    f.library.take_back(None, &back).unwrap();
    assert_eq!(f.all_said(), before);
    assert_eq!(f.names(None).len(), 2);
    // A person the answer made goes too.
    let (_, back) = f.answer(&named("Opa", &[a, c], &[b]));
    f.library.take_back(None, &back).unwrap();
    assert_eq!((f.all_said(), f.names(None).len()), (before.clone(), 2));
    // Unless something is said of them by now.
    let (opa, back) = f.answer(&named("Opa", &[a], &[]));
    f.say(None, e, IsNot(opa));
    f.library.take_back(None, &back).unwrap();
    assert_eq!(f.said(None, a), before[&a]);
    assert_eq!(f.names(None).len(), 3);
}

#[test]
fn what_went_meanwhile_does_not_come_back() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let (oma, opa) = (f.named(None, "Oma"), f.named(None, "Opa"));
    f.say(None, a, Is(oma));
    f.say(None, a, IsNot(opa));
    let (_, back) = f.answer(&named("Emma", &[a, b], &[]));
    f.library.remove_person(None, oma).unwrap();
    // Nobody else can take it back.
    f.library.take_back(USER, &back).unwrap();
    assert_eq!(f.all_said().len(), 2);
    // The photo is in no tour any more: only what the user said kept the faces.
    f.tour(None, 1, 2);
    assert_eq!(f.ids(None), [a, b]);
    f.library.take_back(None, &back).unwrap();
    assert_eq!(f.all_said(), Said::from([(a, vec![IsNot(opa)])]));
    assert_eq!((f.ids(None), f.pictures()), (vec![a], 1));
    // Once more, now that a face is gone.
    f.library.take_back(None, &back).unwrap();
    assert_eq!((f.ids(None), f.rows("verdicts")), (vec![a], 1));
}

#[test]
fn a_person_is_added_with_chosen_faces() {
    let f = Fixture::new();
    let [a, ..] = f.five();
    let add = |name, faces: &[_]| {
        let added = f.library.add_person(None, name, faces);
        added.map(|(person, _)| person)
    };
    // The first is known from the tour, at nearly the same place.
    let emma = add("Emma", &[([1; 32], face(0.005)), ([9; 32], face(0.1))]).unwrap();
    assert_eq!((f.ids(None).len(), f.pictures()), (6, 6));
    assert_eq!(f.said(None, a), [Is(emma)]);
    let other = f.faces(None).into_iter().find(|row| row.photo == [9; 32]);
    let other = other.unwrap().id;
    assert_eq!(f.said(None, other), [Is(emma)]);
    // More photos for the same person, one of them for the second time.
    let again = add("emma", &[([9; 32], face(0.1)), ([8; 32], face(0.1))]);
    assert_eq!(again, Ok(emma));
    assert_eq!((f.ids(None).len(), f.all_said().len()), (7, 3));
    assert_eq!(f.names(None).len(), 1);
}

#[test]
fn nobody_is_added_without_a_face() {
    let f = Fixture::new();
    let chosen = [([9; 32], face(0.1)), ([8; 32], face(0.1))];
    let add = |name, faces: &[_]| {
        let added = f.library.add_person(None, name, faces);
        added.map(|(person, _)| person)
    };
    assert_eq!(add("Emma", &chosen), Err(LibraryError::FacesOff));
    f.library.set_faces_on(None, true).unwrap();
    assert_eq!(add("Emma", &[]), Err(NOT_FOUND));
    assert_eq!(add(" ", &chosen), Err(LibraryError::BadName));
    // All of them or none.
    let db = Connection::open(f.dir.path().join("data").join(FILE)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER no BEFORE INSERT ON faces WHEN substr(NEW.photo, 1, 1) = x'08'
         BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .unwrap();
    assert!(add("Emma", &chosen).is_err());
    assert!(f.names(None).is_empty() && f.ids(None).is_empty());
    assert_eq!(f.pictures(), 0);
}

#[test]
fn a_person_who_was_added_can_be_taken_back() {
    let f = Fixture::new();
    let [a, b, ..] = f.five();
    let oma = f.named(None, "Oma");
    f.say(None, a, Is(oma));
    f.say(None, b, IsNot(oma));
    let before = f.all_said();
    let add = |name, faces: &[_]| f.library.add_person(None, name, faces).ok().unwrap();
    // Two that are known, and one photo from elsewhere, some of them chosen twice.
    let chosen = [
        ([1; 32], face(0.0)),
        ([1; 32], face(0.0)),
        ([1; 32], face(0.2)),
        ([9; 32], face(0.1)),
        ([9; 32], face(0.1)),
    ];
    let (emma, back) = add("Emma", &chosen);
    assert_eq!((f.ids(None).len(), f.pictures()), (6, 6));
    assert_eq!(f.said(None, a), [Is(emma)]);
    f.library.take_back(None, &back).unwrap();
    assert_eq!(f.all_said(), before);
    assert_eq!(f.names(None), [Some("Oma".into())]);
    assert_eq!((f.ids(None).len(), f.pictures()), (5, 5));

    // Who was there before stays, with what was said of an added face since then.
    let (_, _) = add("Oma", &chosen[3..4]);
    let before = f.all_said();
    let (_, back) = add("Emma", &chosen[3..4]);
    f.library.take_back(None, &back).unwrap();
    assert_eq!(f.all_said(), before);
    assert_eq!((f.ids(None).len(), f.pictures()), (6, 6));

    // A face on a photo of Base stays, too: the search would find it again.
    f.tour(None, 2, 2);
    let (_, back) = add("Emma", &[([2; 32], face(0.1))]);
    f.library.take_back(None, &back).unwrap();
    assert_eq!((f.ids(None).len(), f.pictures()), (7, 7));
    assert_eq!(f.all_said(), before);
}

#[test]
fn named_persons_are_counted() {
    let f = Fixture::new();
    f.library.person_ignored(None).unwrap();
    assert_eq!(f.library.person_count(None), Ok(0));
    f.named(None, "Emma");
    f.named(None, "Oma");
    f.named(USER, "Opa");
    assert_eq!(f.library.person_count(None), Ok(2));
}

#[test]
fn the_faces_of_one_photo_are_found() {
    let f = Fixture::new();
    let faces = f.five();
    f.tour(None, 2, 2);
    f.found(None, 2);
    let on = |owner, content: u8| f.library.faces_with(owner, &[content; 32]).unwrap();
    let all = f.library.face_places(None).unwrap();
    let mut found = on(None, 1);
    found.sort_by_key(|face| face.id);
    assert_eq!(found.iter().map(|face| face.id).collect::<Vec<_>>(), faces);
    assert!(found.iter().all(|face| all.contains(face)));
    assert!(on(USER, 1).is_empty() && on(None, 9).is_empty());
}

#[test]
fn the_photos_that_are_shown_are_known_by_content() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("1", 1), ("2", 2), ("3", 3)]);
    f.put(None, b, &[("2", 2)]);
    let theirs = f.folder(USER, "c");
    f.put(USER, theirs, &[("4", 4), ("1", 1)]);
    f.gone(None, a, &["2", "3"]);
    let wanted = f.photos(None).into_iter().map(|p| (p.print, p.id));
    let wanted: HashMap<_, _> = wanted.collect();
    assert_eq!(wanted.len(), 2);
    assert_eq!(f.library.photo_ids(None).unwrap(), wanted);
}
