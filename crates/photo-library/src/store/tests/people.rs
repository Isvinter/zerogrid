//! Persons and what the user said of faces. First what the tests of faces share.

use face_prints::{DIM, Print};

use super::*;
use crate::{FaceRow, NewFace, Person, Verdict};
use Verdict::{Is, IsNot};

/// An invented print: all of its length in one number.
pub fn print(seed: usize) -> Print {
    let mut bytes = [0; 2 * DIM];
    bytes[2 * seed..2 * seed + 2].copy_from_slice(&i16::MAX.to_le_bytes());
    Print::from_bytes(&bytes).unwrap()
}

/// A face at this place from the left, a tenth of the photo wide.
pub fn face(x: f32) -> NewFace {
    NewFace {
        area: [x, 0.5, 0.1, 0.1],
        width_px: 80,
        score: 0.9,
        print: print(1),
        picture: b"picture".to_vec(),
    }
}

impl Fixture {
    /// A tour photo with this content.
    pub fn tour(&self, owner: Owner, media: u128, content: u8) {
        let print = tour_print(content);
        let media = Uuid::from_u128(media);
        self.library.put_tour_print(owner, media, &print).unwrap();
    }

    /// Finds one face on this content, with version 1.
    pub fn found(&self, owner: Owner, content: u8) -> Uuid {
        self.search(owner, content, &[face(0.1)])[0]
    }

    pub fn search(&self, owner: Owner, content: u8, faces: &[NewFace]) -> Vec<Uuid> {
        self.library.set_faces_on(owner, true).unwrap();
        let put = self.library.put_faces(owner, &[content; 32], 1, faces);
        put.unwrap()
    }

    pub fn named(&self, owner: Owner, name: &str) -> Uuid {
        self.library.person_named(owner, name).unwrap()
    }

    pub fn say(&self, owner: Owner, face: Uuid, verdict: Verdict) {
        self.library.decide(owner, &[(face, verdict)]).unwrap();
    }

    pub fn said(&self, owner: Owner, face: Uuid) -> Vec<Verdict> {
        let mut all = self.library.verdicts(owner).unwrap();
        all.remove(&face).unwrap_or_default()
    }

    pub fn faces(&self, owner: Owner) -> Vec<FaceRow> {
        self.library.faces(owner).unwrap()
    }

    pub fn ids(&self, owner: Owner) -> Vec<Uuid> {
        self.faces(owner).iter().map(|face| face.id).collect()
    }

    pub fn unsearched(&self, owner: Owner) -> Vec<u8> {
        let photos = self.library.unsearched(owner, 1).unwrap();
        photos.iter().map(|photo| photo[0]).collect()
    }

    /// How many pictures of faces are on the disk, whoever has them.
    pub fn pictures(&self) -> usize {
        let Ok(files) = fs::read_dir(self.dir.path().join("data/photo-faces")) else {
            return 0;
        };
        files
            .filter(|f| f.as_ref().unwrap().path().is_file())
            .count()
    }

    pub fn names(&self, owner: Owner) -> Vec<Option<String>> {
        let persons = self.library.persons(owner).unwrap();
        persons.into_iter().map(|person| person.name).collect()
    }
}

fn some(name: &str) -> Option<String> {
    Some(name.into())
}

#[test]
fn a_name_is_one_person_however_it_is_written() {
    let f = Fixture::new();
    let zoe = f.named(None, "Zo\u{eb}  \t Maria");
    for same in [
        "Zoë Maria",
        "  zoe\u{308} maria\n",
        "ZOË MARIA",
        "Zo\u{200b}ë\u{a0}Maria",
    ] {
        assert_eq!(f.named(None, same), zoe, "{same:?}");
    }
    // As it was written first.
    assert_eq!(f.names(None), [some("Zo\u{eb} Maria")]);
    assert_ne!(f.named(None, "Zoe Maria"), zoe);
    assert_ne!(f.named(USER, "Zoë Maria"), zoe);
}

#[test]
fn a_name_turns_no_text_around() {
    let f = Fixture::new();
    let emma = f.named(None, "\u{202e}Em\u{2066}ma \u{2069}\u{202c}");
    assert_eq!(f.names(None), [some("Emma")]);
    assert_eq!(f.named(None, "Emma"), emma);
    assert_eq!(f.library.rename_person(None, emma, "\u{202a}Oma"), Ok(emma));
    assert_eq!(f.names(None), [some("Oma")]);
    // What joins two signs to one stays.
    let family = "Oma \u{1f469}\u{200d}\u{1f467}";
    f.library.rename_person(None, emma, family).unwrap();
    assert_eq!(f.names(None), [some(family)]);
}

#[test]
fn a_bad_name_is_refused() {
    let f = Fixture::new();
    let emma = f.named(None, "Emma");
    let long = "ä".repeat(61);
    for bad in [
        "",
        "  \t\n ",
        "\u{200b}",
        "\u{202e} \u{2069}",
        "Em\u{7}ma",
        &long,
        &"x".repeat(200),
    ] {
        let refused = Err(LibraryError::BadName);
        assert_eq!(f.library.person_named(None, bad), refused);
        assert_eq!(f.library.rename_person(None, emma, bad), refused);
    }
    // Characters count, not bytes, and those that are left after all.
    f.named(None, &"ä".repeat(60));
    f.named(None, &format!("  {}  ", "a\u{308}b".repeat(30)));
    assert_eq!(f.names(None).len(), 3);
}

#[test]
fn those_who_do_not_matter_are_one_person_without_a_name() {
    let f = Fixture::new();
    let nobody = f.library.person_ignored(None).unwrap();
    assert_eq!(f.library.person_ignored(None), Ok(nobody));
    assert_ne!(f.library.person_ignored(USER), Ok(nobody));
    let person = Person {
        id: nobody,
        name: None,
    };
    assert_eq!(f.library.persons(None).unwrap(), [person]);
    // A name would make all of them somebody.
    let named = f.library.rename_person(None, nobody, "Emma");
    assert_eq!(named, Err(LibraryError::NotFound));
    f.library.remove_person(None, nobody).unwrap();
    assert!(f.names(None).is_empty());
}

#[test]
fn a_person_gets_the_name_as_it_was_typed_last() {
    let f = Fixture::new();
    let emma = f.named(None, "emma");
    assert_eq!(f.library.rename_person(None, emma, " Emma "), Ok(emma));
    assert_eq!(f.names(None), [some("Emma")]);
    assert_eq!(f.library.rename_person(None, emma, "Oma"), Ok(emma));
    assert_eq!(f.names(None), [some("Oma")]);
    // The old name is free again.
    assert_ne!(f.named(None, "Emma"), emma);
}

#[test]
fn renaming_to_the_name_of_another_makes_both_one() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let x = [0.0, 0.2, 0.4, 0.6, 0.8];
    let faces = f.search(None, 1, &x.map(face));
    let (granny, oma, opa) = (
        f.named(None, "Granny"),
        f.named(None, "oma"),
        f.named(None, "Opa"),
    );
    let said = [
        (0, Is(granny)),
        // They contradict each other now: who it is counts more than who not.
        (1, Is(granny)),
        (1, IsNot(oma)),
        (2, IsNot(granny)),
        (2, Is(oma)),
        (3, IsNot(granny)),
        (3, IsNot(oma)),
        (4, IsNot(granny)),
        (4, Is(opa)),
    ];
    let said = said.map(|(at, verdict)| (faces[at], verdict));
    f.library.decide(None, &said).unwrap();
    assert_eq!(f.library.rename_person(None, granny, "Oma"), Ok(oma));
    assert_eq!(f.names(None), [some("Oma"), some("Opa")]);
    for at in [0, 1, 2] {
        assert_eq!(f.said(None, faces[at]), [Is(oma)], "{at}");
    }
    assert_eq!(f.said(None, faces[3]), [IsNot(oma)]);
    assert_eq!(f.said(None, faces[4]), [Is(opa), IsNot(oma)]);
}

#[test]
fn a_face_is_one_person_and_may_not_be_many() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let face = f.found(None, 1);
    let (emma, oma, opa) = (
        f.named(None, "Emma"),
        f.named(None, "Oma"),
        f.named(None, "Opa"),
    );
    f.say(None, face, IsNot(emma));
    f.say(None, face, IsNot(oma));
    f.say(None, face, IsNot(oma));
    assert_eq!(f.said(None, face), [IsNot(emma), IsNot(oma)]);
    f.say(None, face, Is(emma));
    assert_eq!(f.said(None, face), [Is(emma), IsNot(oma)]);
    f.say(None, face, Is(opa));
    assert_eq!(f.said(None, face), [Is(opa), IsNot(oma)]);
    f.say(None, face, IsNot(emma));
    assert_eq!(f.said(None, face).len(), 3);
    f.say(None, face, IsNot(opa));
    assert!(!f.said(None, face).contains(&Is(opa)));
    assert!(f.said(None, face).contains(&IsNot(opa)));
    f.library.undecide(None, face).unwrap();
    assert!(f.said(None, face).is_empty());
    assert_eq!(f.ids(None), [face]);
}

#[test]
fn all_of_what_is_said_together_counts_or_nothing() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let face = f.found(None, 1);
    let emma = f.named(None, "Emma");
    let nobody = Uuid::from_u128(77);
    let not_found = Err(LibraryError::NotFound);
    for unknown in [
        (nobody, Is(emma)),
        (face, Is(nobody)),
        (face, IsNot(nobody)),
    ] {
        let said = f.library.decide(None, &[(face, Is(emma)), unknown]);
        assert_eq!(said, not_found);
        assert!(f.said(None, face).is_empty());
    }
    assert_eq!(f.library.undecide(None, nobody), not_found);
    assert_eq!(f.library.remove_person(None, nobody), not_found);
}

#[test]
fn a_person_who_goes_takes_only_what_was_said_of_them() {
    let f = Fixture::new();
    f.tour(None, 1, 1);
    let faces = f.search(None, 1, &[face(0.1), face(0.5)]);
    let (emma, oma) = (f.named(None, "Emma"), f.named(None, "Oma"));
    f.say(None, faces[0], Is(emma));
    f.say(None, faces[1], IsNot(emma));
    f.say(None, faces[1], Is(oma));
    f.library.remove_person(None, emma).unwrap();
    assert_eq!(f.names(None), [some("Oma")]);
    assert!(f.said(None, faces[0]).is_empty());
    assert_eq!(f.said(None, faces[1]), [Is(oma)]);
    assert_eq!((f.ids(None), f.pictures()), (faces, 2));
    assert!(f.unsearched(None).is_empty());
}

#[test]
fn persons_and_faces_show_nothing_private_in_logs() {
    let f = Fixture::new();
    f.tour(None, 1, 7);
    f.found(None, 7);
    f.named(None, "Emma");
    let text = format!(
        "{:?} {:?} {:?} {}",
        f.library.persons(None).unwrap(),
        f.faces(None),
        face(0.123),
        LibraryError::BadName
    );
    // The last one is how a picture begins; "112" alone may be part of an id.
    for word in ["Emma", "0.123", "7, 7", "112, 105"] {
        assert!(!text.contains(word), "{word}");
    }
}
