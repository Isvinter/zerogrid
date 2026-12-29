//! Finding photos by who is on them. The faces are invented numbers.

use face_prints::{DIM, Print};
use photo_library::{NewFace, Verdict};

use super::*;
use crate::faces::tests::{lay_over, renew};

/// The face of somebody, or with less `likeness` than 1 of one a little like them.
pub(crate) fn face_of(somebody: usize, likeness: f32) -> NewFace {
    let mut values = [0_i16; DIM];
    values[somebody] = (likeness * 32767.0) as i16;
    values[DIM - 1 - somebody] = ((1.0 - likeness * likeness).sqrt() * 32767.0) as i16;
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    NewFace {
        area: [0.1 + somebody as f32 / 10.0, 0.2, 0.05, 0.05],
        width_px: 80,
        score: 0.9,
        print: Print::from_bytes(&bytes).unwrap(),
        picture: Vec::new(),
    }
}

impl Setup {
    fn owner(&self) -> photo_library::Owner {
        owner_of(self.place.app.photo_changes().0).unwrap()
    }

    fn library(&self) -> &Library {
        self.place.photos.library().unwrap()
    }

    /// Finds these faces on a photo of a tour, whose content is read then, or of a
    /// folder.
    pub fn faces(&self, photo: Uuid, faces: &[NewFace]) -> Vec<Uuid> {
        let (library, owner) = (self.library(), self.owner());
        library.set_faces_on(owner, true).unwrap();
        self.hand_over();
        let of_tour = library.tour_print(owner, photo).unwrap();
        let print = of_tour.map(|print| print.print);
        let of_folder = || library.content(owner, photo).unwrap().unwrap().print;
        let print = print.unwrap_or_else(of_folder);
        library.put_faces(owner, &print, 1, faces).unwrap()
    }

    fn say(&self, face: Uuid, verdict: Verdict) {
        self.library()
            .decide(self.owner(), &[(face, verdict)])
            .unwrap();
        lay_over(&self.place, &self.accounts);
    }

    /// The user says that somebody of this name is on the photo.
    pub fn is_on(&self, photo: Uuid, somebody: usize, name: &str) -> Uuid {
        let face = self.faces(photo, &[face_of(somebody, 1.0)])[0];
        let person = self.library().person_named(self.owner(), name).unwrap();
        self.say(face, Verdict::Is(person));
        person
    }

    fn found(&self, text: &str) -> Vec<Uuid> {
        self.hits(json!({ "text": text }))
    }

    fn with(&self, person: Uuid) -> Vec<Uuid> {
        self.hits(json!({ "person": person }))
    }
}

/// A photo of a tour and three of a folder, the newest first.
fn four(s: &Setup) -> [Uuid; 4] {
    let tour = s.of_tour("tour", Some("2026-05-01T12:00:00Z"));
    let names = [
        "IMG-20250701-1.jpg",
        "IMG-20240701-1.jpg",
        "IMG-20230101-1.jpg",
    ];
    let (_, path) = s.folder("a", &names);
    let [a, b, c] = names.map(|name| s.id(&path.join(name)));
    [tour, a, b, c]
}

#[test]
fn each_word_is_what_a_photo_shows_or_who_is_on_it() {
    let s = Setup::new();
    let [tour, a, b, c] = four(&s);
    let of_tour = label(&["Schnee"]);
    s.place.app.set_photo_label(tour, &of_tour).unwrap();
    s.label(b, &["Schnee"]);
    s.is_on(tour, 1, "Emma");
    s.is_on(a, 1, "Emma");
    s.is_on(c, 2, "Anna-Lena");
    assert_eq!(s.found("emma"), [tour, a]);
    assert_eq!(s.found("EMM"), [tour, a]);
    assert!(s.found("mma").is_empty());
    assert_eq!(s.found("emma schnee"), [tour]);
    assert_eq!(s.found("schnee"), [tour, b]);
    for text in ["anna lena", "Anna-Lena", "annalena", "lena"] {
        assert_eq!(s.found(text), [c], "{text}");
    }
    // Without a label it is found, and still has none.
    assert_eq!(s.counts(json!({ "text": "emma" })), (2, 4, 2));
    // Who is on a photo does not say what it shows, but is one of the people.
    assert_eq!(
        s.hits(json!({ "text": "emma", "shows": "landscape" })),
        [tour]
    );
    assert!(
        s.hits(json!({ "text": "emma", "shows": "people" }))
            .is_empty()
    );
    assert_eq!(s.found("leute"), [tour, a, c]);
    // Nothing looked for: all photos, as ever.
    assert_eq!(s.counts(json!({})), (4, 4, 2));
}

#[test]
fn only_who_is_on_a_photo_for_sure_finds_it() {
    let s = Setup::new();
    let [tour, a, b, c] = four(&s);
    let emma = s.is_on(tour, 1, "Emma");
    s.faces(a, &[face_of(1, 1.0)]);
    let asked = s.faces(b, &[face_of(1, 0.25)])[0];
    let stranger = s.faces(c, &[face_of(3, 1.0)])[0];
    let nobody = s.library().person_ignored(None).unwrap();
    s.say(stranger, Verdict::Is(nobody));
    renew(&s.place, &s.accounts);
    let who = s.place.photos.faces.who(None).unwrap();
    let standing = who.people.named[&asked].standing;
    assert_eq!(standing, photo_library::Standing::Unsure);
    assert_eq!(s.found("emma"), [tour, a]);
    assert_eq!(s.with(emma), [tour, a]);
    assert_eq!(s.found("leute"), [tour, a]);
    assert!(s.with(nobody).is_empty());
    s.say(asked, Verdict::Is(emma));
    assert_eq!(s.with(emma), [tour, a, b]);
}

#[test]
fn a_person_is_found_with_all_the_rest_of_a_query() {
    let s = Setup::new();
    let [tour, a, b, c] = four(&s);
    let emma = [tour, a, b].map(|photo| s.is_on(photo, 1, "Emma"))[0];
    let oma = s.is_on(c, 2, "Oma");
    s.label(b, &["Schnee"]);
    assert_eq!(s.with(emma), [tour, a, b]);
    assert_eq!(s.with(oma), [c]);
    assert_eq!(s.counts(json!({ "person": emma })), (3, 4, 3));
    assert_eq!(s.hits(json!({ "person": emma, "month": 7 })), [a, b]);
    let month = json!({ "person": emma, "month": 7, "years": [2024, 2024] });
    assert_eq!(s.counts(month), (1, 1, 0));
    assert_eq!(s.hits(json!({ "person": emma, "source": "tours" })), [tour]);
    assert_eq!(s.hits(json!({ "person": emma, "text": "schnee" })), [b]);
    assert_eq!(s.hits(json!({ "person": emma, "shows": "landscape" })), [b]);
    assert!(s.hits(json!({ "person": emma, "text": "oma" })).is_empty());
    // Somebody who is gone, or never was.
    assert!(s.with(Uuid::from_u128(5)).is_empty());
    s.library().remove_person(None, emma).unwrap();
    lay_over(&s.place, &s.accounts);
    assert!(s.with(emma).is_empty());
    assert!(s.found("emma").is_empty());
}

#[test]
fn what_the_user_says_holds_at_the_next_search_and_no_photo_is_read_again() {
    let s = Setup::new();
    let [tour, a, ..] = four(&s);
    let emma = s.is_on(tour, 1, "Emma");
    let guessed = s.faces(a, &[face_of(1, 1.0)])[0];
    renew(&s.place, &s.accounts);
    assert_eq!(s.found("emma"), [tour, a]);
    let kept = || Arc::as_ptr(s.place.photos.memory().as_ref().unwrap());
    let before = kept();

    s.library().rename_person(None, emma, "Oma").unwrap();
    lay_over(&s.place, &s.accounts);
    assert!(s.found("emma").is_empty());
    assert_eq!(s.found("oma"), [tour, a]);
    s.say(guessed, Verdict::IsNot(emma));
    assert_eq!(s.found("oma"), [tour]);
    // Nor for the faces that are found in the background.
    s.library().put_faces(None, &[7; 32], 1, &[]).unwrap();
    s.faces(a, &[face_of(4, 1.0)]);
    assert_eq!(s.found("oma"), [tour]);
    assert_eq!(kept(), before, "the photos were read again");

    // Photos that come do not change who is known.
    let who = || Arc::as_ptr(&s.place.photos.faces.who(None).unwrap());
    let known = who();
    let new = s.of_tour("new", None);
    assert_eq!(s.counts(json!({})).0, 5);
    assert_ne!(kept(), before);
    assert_eq!((s.found("oma"), who()), (vec![tour], known));
    s.is_on(new, 1, "Oma");
    assert_eq!(s.found("oma"), [new, tour]);
}

#[test]
fn a_photo_in_a_tour_and_a_folder_has_the_same_people() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["same.jpg"]);
    let of_folder = s.id(&path.join("same.jpg"));
    let emma = s.is_on(of_folder, 1, "Emma");
    // Two faces of one person, as in a mirror.
    let mut second = face_of(1, 1.0);
    second.area[1] = 0.7;
    let both = s.faces(of_folder, &[face_of(1, 1.0), second]);
    s.say(both[1], Verdict::Is(emma));
    assert_eq!(s.found("emma"), [of_folder]);
    let info = s.place.photos.info(&s.place.app, of_folder, false, &west());
    assert_eq!(info.unwrap().people, ["Emma"]);
    let tour = s.of_tour("same.jpg", None);
    // Until its content was read nothing is known of it.
    assert_eq!(s.found("emma"), [of_folder]);
    s.hand_over();
    assert_eq!(s.found("emma"), [tour]);
    assert_eq!(s.with(emma), [tour]);
}

#[test]
fn without_what_is_known_of_faces_all_else_is_found() {
    let s = Setup::new();
    let [tour, a, ..] = four(&s);
    s.label(a, &["Berg"]);
    let emma = s.is_on(tour, 1, "Emma");
    // As just after the start.
    s.place.photos.faces.close();
    assert_eq!(s.found("berg"), [a]);
    assert!(s.found("emma").is_empty());
    assert!(s.with(emma).is_empty());
    assert_eq!(s.counts(json!({})), (4, 4, 3));
}

#[test]
fn nobody_is_found_for_another_account() {
    let (place, accounts) = Place::signed_in("library-find-people");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let photo = s.of_tour("tour", None);
    let emma = s.is_on(photo, 1, "Emma");
    assert_eq!((s.found("emma"), s.with(emma)), (vec![photo], vec![photo]));
    // Another account without a word to the faces, which closes nothing.
    let kim = Uuid::from_u128(0xb2);
    let mut storage = core_storage::Storage::open(&s.place.dir.join("outdoor.sqlite")).unwrap();
    let mut account = storage.account(ALEX).unwrap().unwrap();
    account.user_id = kim;
    account.login = "kim".into();
    storage.save_account(&account).unwrap();
    // The same photo in a folder of theirs.
    let path = s.folders.with("theirs", &[]);
    picture(&path.join("1.jpg"), "tour");
    let library = s.library();
    let theirs = library.add_folder(Some(kim), &path).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    library
        .read_folder(Some(kim), theirs, &[], &stop, &|_| {})
        .unwrap();
    core_app::testing::open_account(&s.place.app, kim).unwrap();
    assert_eq!(s.counts(json!({})), (1, 1, 1));
    assert!(s.found("emma").is_empty() && s.with(emma).is_empty());
    fs::remove_dir_all(&s.place.dir).unwrap();
}
