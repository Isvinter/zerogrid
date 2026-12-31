//! Who is on a photo. The faces are invented numbers.

use face_prints::{DIM, Print};
use photo_library::{NewFace, TourPrint, Verdict};

use super::*;

/// The face of somebody, or with less `likeness` than 1 of one a little like them.
fn face_of(somebody: usize, likeness: f32) -> NewFace {
    let mut values = [0_i16; DIM];
    values[somebody] = (likeness * 32767.0) as i16;
    values[DIM - 1 - somebody] = ((1.0 - likeness * likeness).sqrt() * 32767.0) as i16;
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    NewFace {
        area: [0.1 + somebody as f32 / 10.0, 0.2, 0.05, 0.05],
        width_px: 80,
        score: 0.9,
        print: Print::from_bytes(&bytes).unwrap(),
        picture: Vec::new(),
    }
}

impl Setup {
    /// Finds these faces on a photo of a tour.
    fn faces(&self, photo: Uuid, faces: &[NewFace]) -> Vec<Uuid> {
        self.library.set_faces_on(self.owner, true).unwrap();
        let print = TourPrint::read(&self.app.photo_file(photo).unwrap()).unwrap();
        let library = &self.library;
        library.put_tour_print(self.owner, photo, &print).unwrap();
        let ids = library.put_faces(self.owner, &print.print, 1, faces);
        ids.unwrap()
    }

    fn is(&self, face: Uuid, person: Uuid) {
        let said = [(face, Verdict::Is(person))];
        self.library.decide(self.owner, &said).unwrap();
    }
}

#[test]
fn only_those_who_are_sure_and_matter_are_on_a_photo() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 240);
    let add = |name| {
        let says = Says {
            taken: Some("2026:06:10 12:00:00"),
            ..Says::default()
        };
        s.attach(tour, name, &says)
    };
    let [said, alike, unsure, ignored] = ["a", "b", "c", "d"].map(add);
    let emma = s.library.person_named(None, "Emma").unwrap();
    let nobody = s.library.person_ignored(None).unwrap();
    s.is(s.faces(said, &[face_of(1, 1.0)])[0], emma);
    s.faces(alike, &[face_of(1, 1.0), face_of(5, 1.0)]);
    s.faces(unsure, &[face_of(1, 0.25)]);
    s.is(s.faces(ignored, &[face_of(3, 1.0)])[0], nobody);
    // A copy in a folder has the same faces, and is the same photo.
    let copy = fs::read(s.app.photo_file(said).unwrap()).unwrap();
    s.folder("a", &[]);
    fs::write(s.path("a").join("copy.jpg"), copy).unwrap();
    let folder = s.library.folders(None).unwrap()[0].id;
    let stop = AtomicBool::new(false);
    let end = s.library.read_folder(None, folder, &[], &stop, &|_| {});
    assert_eq!(end.unwrap(), ReadEnd::Done);

    let input = s.gather(&of_2026());
    assert_eq!(ids(&input), sorted([said, alike, unsure, ignored]));
    let on = |id| {
        let offer = &of(&input, id).offer;
        (offer.persons.clone(), offer.faces.len())
    };
    assert_eq!(on(said), (vec![emma], 1));
    assert_eq!(on(alike), (vec![emma], 2));
    assert_eq!(on(unsure), (vec![], 1));
    assert_eq!(on(ignored), (vec![], 1));
}

/// Two runs over the same photos are to make the same book.
#[test]
fn persons_and_faces_have_one_order() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let photo = s.attach(tour, "a", &Says::default());
    let mut found: Vec<_> = (0..6).map(|n| face_of(n, 1.0)).collect();
    found[4].area = [0.0, 0.5, 0.4, 0.4];
    let faces = s.faces(photo, &found);
    let names = ["Paul", "Emma", "Oma", "Opa"];
    let mut persons = names.map(|name| s.library.person_named(None, name).unwrap());
    for (face, person) in faces.iter().zip(persons) {
        s.is(*face, person);
    }
    persons.sort_unstable();
    for _ in 0..3 {
        let input = s.gather(&of_2026());
        let offer = &input.photos[0].offer;
        assert_eq!(offer.persons, persons);
        assert_eq!(offer.faces[0], found[4].area);
        assert_eq!(offer.faces.len(), 6);
        assert_eq!(s.gather(&of_2026()), input);
    }
}
