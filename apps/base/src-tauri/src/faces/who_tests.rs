//! What is kept in memory of who is who.

use std::sync::mpsc;
use std::time::Duration;

use core_storage::Scope;
use jiff::tz::TimeZone;
use photo_library::{NewFace, Standing, Verdict};
use uuid::Uuid;

use super::tests::{MINE, Setup, print};
use super::*;
use crate::account::tests::ALEX;

pub(super) const ALEX_OF: Owner = Some(ALEX);

pub(super) fn new_face(seed: usize, x: f32) -> NewFace {
    NewFace {
        area: [x, 0.2, 0.1, 0.1],
        width_px: 80,
        score: 0.9,
        print: print(seed),
        picture: Vec::new(),
    }
}

impl Setup {
    /// A tour photo with these faces.
    pub(super) fn photo_with(&self, photo: u8, seeds: &[usize]) -> Vec<Uuid> {
        let media = self.in_tour(photo);
        let content = self
            .library()
            .tour_print(None, media)
            .unwrap()
            .unwrap()
            .print;
        let faces = seeds.iter().zip(0u8..);
        let faces: Vec<_> = faces
            .map(|(seed, n)| new_face(*seed, f32::from(n) / 10.0))
            .collect();
        self.library()
            .put_faces(None, &content, VERSION, &faces)
            .unwrap()
    }

    pub(super) fn renew_while(&self, meanwhile: impl FnOnce()) {
        let place = &self.place;
        let zone = TimeZone::fixed(jiff::tz::offset(2));
        let memory = &self.faces().who;
        memory
            .renew_while(&place.app, &self.accounts, self.library(), &zone, meanwhile)
            .unwrap();
    }

    pub(super) fn renew(&self) {
        self.renew_while(|| {});
    }

    pub(super) fn lay_over(&self) {
        let memory = &self.faces().who;
        memory.lay_over(&self.accounts, self.library()).unwrap();
    }

    pub(super) fn is(&self, face: Uuid, name: &str) -> Uuid {
        let person = self.library().person_named(None, name).unwrap();
        let said = [(face, Verdict::Is(person))];
        self.library().decide(None, &said).unwrap();
        person
    }

    pub(super) fn who(&self) -> Arc<Who> {
        self.faces().who(None).unwrap()
    }

    pub(super) fn standing(&self, face: Uuid) -> Option<Standing> {
        self.who()
            .people
            .named
            .get(&face)
            .map(|named| named.standing)
    }
}

#[test]
fn what_the_user_says_shows_at_once_and_the_rest_later() {
    let setup = Setup::new();
    assert!(setup.faces().who(None).is_none());
    let faces: Vec<Uuid> = (1..=3).map(|n| setup.photo_with(n, &[1])[0]).collect();
    setup.renew();
    let first = setup.who();
    assert_eq!((first.people.groups.len(), first.open), (1, 1));
    assert_eq!(setup.faces().told(setup.library(), MINE).unwrap().open, 1);

    let emma = setup.is(faces[0], "Emma");
    setup.lay_over();
    let laid = setup.who();
    assert_eq!(laid.people.named.len(), 1);
    assert_eq!(setup.standing(faces[0]), Some(Standing::Confirmed));
    assert!(laid.number > first.number);
    assert_eq!((laid.persons.len(), laid.verdicts.len()), (1, 1));

    setup.renew();
    let whole = setup.who();
    assert_eq!(setup.standing(faces[1]), Some(Standing::Sure));
    assert_eq!(whole.people.named[&faces[2]].person, emma);
    assert_eq!((whole.people.groups.len(), whole.open), (0, 0));
    assert!(whole.number > laid.number);

    // Nothing changed since: nothing is calculated.
    setup.renew_while(|| panic!("calculated"));
    assert_eq!(setup.who().number, whole.number);
}

#[test]
fn who_was_confirmed_is_known_before_the_first_calculation() {
    let setup = Setup::new();
    let face = setup.photo_with(1, &[1])[0];
    setup.is(face, "Oma");
    setup.renew_while(|| {
        assert_eq!(setup.standing(face), Some(Standing::Confirmed));
    });
}

#[test]
fn what_is_said_during_a_calculation_holds_after_it() {
    let setup = Setup::new();
    let (a, b) = (setup.photo_with(1, &[1])[0], setup.photo_with(2, &[1])[0]);
    let emma = setup.is(a, "Emma");
    setup.renew_while(|| {
        let no = [(b, Verdict::IsNot(emma))];
        setup.library().decide(None, &no).unwrap();
        setup.lay_over();
    });
    assert_eq!(setup.standing(b), None);
    // And it is known that it is to be calculated again.
    let mut again = false;
    setup.renew_while(|| again = true);
    assert!(again);
}

#[test]
fn two_that_ask_at_once_have_it_calculated_once() {
    let setup = Setup::new();
    setup.photo_with(1, &[1]);
    let (begun, has_begun) = mpsc::channel();
    let (over, is_over) = mpsc::channel::<()>();
    std::thread::scope(|threads| {
        let setup = &setup;
        let first = threads.spawn(move || {
            setup.renew_while(|| {
                begun.send(()).unwrap();
                // The other one waits for this, so that is not heard.
                assert!(is_over.recv_timeout(Duration::from_millis(300)).is_err());
            });
        });
        has_begun.recv().unwrap();
        setup.renew_while(|| panic!("calculated twice"));
        let _ = over.send(());
        first.join().unwrap();
    });
    let number = setup.who().number;
    setup.renew();
    assert_eq!(setup.who().number, number);
}

#[test]
fn faces_have_the_local_time_of_their_tour() {
    let setup = Setup::new();
    let face = setup.photo_with(1, &[1])[0];
    let of_folder = {
        setup.folder("a", &[2]);
        let photo = setup.library().photos(None).unwrap().remove(0);
        let faces = [new_face(2, 0.1)];
        let ids = setup
            .library()
            .put_faces(None, &photo.print, VERSION, &faces);
        (ids.unwrap()[0], photo.taken.unwrap().local_ms)
    };
    setup.renew();
    let photo = setup.place.app.tour_photos().unwrap().photos.remove(0).0;
    let wanted = photo.time_ms.map(|ms| ms + 2 * 3_600_000);
    assert!(wanted.is_some());
    let who = setup.who();
    assert_eq!(who.faces[&face].taken_ms, wanted);
    assert_eq!(who.faces[&of_folder.0].taken_ms, Some(of_folder.1));
}

#[test]
fn nothing_is_given_to_another_owner() {
    let setup = Setup::new();
    setup.photo_with(1, &[1]);
    setup.renew();
    assert!(setup.faces().who(None).is_some());
    assert!(setup.faces().who(ALEX_OF).is_none());
    let other = setup.faces().told(setup.library(), Scope::Owner(ALEX));
    assert_eq!(other.unwrap().open, 0);
}

#[test]
fn a_calculation_that_began_before_all_was_forgotten_is_not_kept() {
    let setup = Setup::new();
    setup.photo_with(1, &[1]);
    setup.renew_while(|| setup.faces().close());
    assert!(setup.faces().who(None).is_none());
    setup.renew();
    let number = setup.who().number;
    setup.faces().close();
    setup.renew();
    // Whoever kept something of before sees that it is old.
    assert!(setup.who().number > number);
}

#[test]
fn a_calculation_that_fails_leaves_the_old_one() {
    let setup = Setup::new();
    let face = setup.photo_with(1, &[1])[0];
    setup.is(face, "Opa");
    setup.renew();
    let number = setup.who().number;
    let db = rusqlite::Connection::open(setup.place.dir.join("photos.sqlite")).unwrap();
    setup.photo_with(2, &[1]);
    db.execute_batch("ALTER TABLE faces RENAME TO away")
        .unwrap();
    let place = &setup.place;
    let memory = &setup.faces().who;
    let failed = memory.renew(&place.app, &setup.accounts, setup.library(), &TimeZone::UTC);
    assert!(failed.is_err());
    assert_eq!(setup.who().number, number);
    assert_eq!(setup.standing(face), Some(Standing::Confirmed));
}
