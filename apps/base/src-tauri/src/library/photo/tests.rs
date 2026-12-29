use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{PASSWORD, Place, code, json_of};
use crate::faces::tests::renew;
use crate::library::find::tests::people::face_of;
use crate::library::find::tests::{Setup, label, west};

#[test]
fn a_photo_of_a_tour_tells_its_time_and_tour() {
    let s = Setup::new();
    let photo = s.of_tour("tour", Some("2026-03-01T01:05:00Z"));
    let without_file = s.of_tour("lost", None);
    let app = &s.place.app;
    app.set_photo_label(photo, &label(&["Berg"])).unwrap();
    let info = |id| {
        s.place
            .photos
            .info(app, id, true, &west())
            .map(|i| json_of(&i))
    };
    assert_eq!(
        info(photo).unwrap(),
        json!({
            "day": "2026-02-28", "clock": "23:05",
            "tour": [s.place.tour, "Rund um den See"], "path": null, "here": true,
            "folder_here": true,
            "label": {
                "shows": "landscape", "people": 0, "words": ["Berg"], "sentence": "Ein Bild."
            },
            "people": [],
        })
    );
    fs::remove_file(app.photo_file(without_file).unwrap()).unwrap();
    let told = info(without_file).unwrap();
    assert_eq!(
        (&told["day"], &told["clock"]),
        (&json!("2027-01-15"), &json!("06:00"))
    );
    assert_eq!(
        (&told["here"], &told["label"]),
        (&json!(false), &json!(null))
    );
    assert_eq!(told["folder_here"], json!(true));
    app.delete_media(photo).unwrap();
    assert_eq!(code(info(photo)), "not_found");
}

#[test]
fn a_label_of_the_same_content_in_a_folder_holds_for_the_tour() {
    let s = Setup::new();
    let photo = s.of_tour("same.jpg", None);
    let (_, path) = s.folder("a", &["same.jpg"]);
    s.hand_over();
    s.label(s.id(&path.join("same.jpg")), &["Berg"]);
    let info = s.place.photos.info(&s.place.app, photo, true, &west());
    assert_eq!(json_of(info.unwrap())["label"]["words"], json!(["Berg"]));
}

#[test]
fn an_account_that_goes_meanwhile_takes_its_photos_along() {
    let (place, accounts) = Place::signed_in("library-photo-late");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let tour = s.of_tour("tour", None);
    let (_, path) = s.folder("a", &["1.jpg"]);
    let id = s.id(&path.join("1.jpg"));
    let (app, photos) = (&s.place.app, &s.place.photos);
    let lock = || s.switch(|app| app.lock());
    let unlock = || s.switch(|app| app.unlock(ALEX, PASSWORD));
    for (id, tour) in [(tour, true), (id, false)] {
        assert!(photos.info_while(app, id, tour, &west(), || {}).is_ok());
        let late = photos.info_while(app, id, tour, &west(), lock);
        assert_eq!(code(late.map(drop)), "not_found");
        unlock();
    }
    let shown = Cell::new(false);
    let reveal = |_: &Path| {
        shown.set(true);
        Ok::<_, String>(())
    };
    assert_eq!(
        code(photos.show_file_while(app, id, reveal, lock)),
        "not_found"
    );
    assert!(!shown.get());
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn a_photo_of_a_folder_tells_its_day_and_path() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["IMG-20260205-1.jpg"]);
    let file = path.join("IMG-20260205-1.jpg");
    let id = s.id(&file);
    s.label(id, &["See"]);
    let info = |id, tour| {
        let info = s.place.photos.info(&s.place.app, id, tour, &west());
        info.map(|i| json_of(&i))
    };
    let told = info(id, false).unwrap();
    // The name tells no time.
    assert_eq!(
        (&told["day"], &told["clock"]),
        (&json!("2026-02-05"), &json!(null))
    );
    assert_eq!((&told["path"], &told["here"]), (&json!(file), &json!(true)));
    assert_eq!(
        (&told["tour"], &told["label"]["words"]),
        (&json!(null), &json!(["See"]))
    );
    assert_eq!(told["folder_here"], json!(true));
    // Each is looked for where it is said to be.
    assert_eq!(code(info(id, true)), "not_found");
    assert_eq!(code(info(Uuid::from_u128(4), false)), "not_found");
    // The disk was pulled.
    fs::rename(&path, path.with_file_name("aside")).unwrap();
    let told = info(id, false).unwrap();
    assert_eq!(
        (&told["path"], &told["here"]),
        (&json!(file), &json!(false))
    );
    assert_eq!(told["label"]["words"], json!(["See"]));
    assert_eq!(told["folder_here"], json!(false));
    // Connected again, but without the file.
    fs::rename(path.with_file_name("aside"), &path).unwrap();
    fs::rename(&file, path.join("other.jpg")).unwrap();
    let told = info(id, false).unwrap();
    assert_eq!(
        (&told["here"], &told["folder_here"]),
        (&json!(false), &json!(true))
    );
}

#[test]
fn only_an_own_file_that_is_there_is_shown() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["1.jpg"]);
    let file = path.join("1.jpg");
    let (id, tour) = (s.id(&file), s.of_tour("tour", None));
    let library = s.place.photos.library().unwrap();
    let kim = Some(Uuid::from_u128(0xb2));
    let theirs = library.add_folder(kim, &path).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    library
        .read_folder(kim, theirs, &[], &stop, &|_| {})
        .unwrap();
    let theirs = library.photos(kim).unwrap()[0].id;

    let shown: RefCell<Vec<PathBuf>> = RefCell::default();
    let show = |id| {
        s.place.photos.show_file(&s.place.app, id, |path| {
            shown.borrow_mut().push(path.to_owned());
            Ok::<_, String>(())
        })
    };
    show(id).unwrap();
    for id in [theirs, tour, Uuid::from_u128(4)] {
        assert_eq!(code(show(id)), "not_found");
    }
    let failed = s
        .place
        .photos
        .show_file(&s.place.app, id, |path| Err(path.to_owned()));
    let failed = failed.unwrap_err();
    assert_eq!(failed.code, "file_manager");
    assert!(!failed.message.contains("1.jpg"));
    // Another file at its place is not the photo.
    fs::write(&file, "something else").unwrap();
    assert_eq!(code(show(id)), "file_away");
    assert_eq!(*shown.borrow(), [file]);
}

#[test]
fn a_photo_tells_who_is_on_it() {
    let s = Setup::new();
    let tour = s.of_tour("tour", None);
    let (_, path) = s.folder("a", &["1.jpg"]);
    let of_folder = s.id(&path.join("1.jpg"));
    let people = |id, tour| {
        let info = s.place.photos.info(&s.place.app, id, tour, &west());
        info.unwrap().people
    };
    assert!(people(tour, true).is_empty() && people(of_folder, false).is_empty());
    s.is_on(tour, 1, "Opa");
    s.is_on(of_folder, 2, "Oma");
    // As a run finds it, both faces at once.
    let faces = s.faces(tour, &[face_of(1, 1.0), face_of(2, 1.0)]);
    assert_eq!(faces.len(), 2);
    renew(&s.place, &s.accounts);
    assert_eq!(people(tour, true), ["Oma", "Opa"]);
    assert_eq!(people(of_folder, false), ["Oma"]);
}

#[test]
fn names_stand_in_the_order_of_a_dictionary() {
    let s = Setup::new();
    let photo = s.of_tour("tour", None);
    let names = ["Zoe", "Ömer", "emma", "Oma", "Opa", "Änne"];
    for (somebody, name) in names.into_iter().enumerate() {
        s.is_on(photo, somebody, name);
    }
    // As a run finds them, all at once.
    let faces: Vec<_> = (0..names.len()).map(|n| face_of(n, 1.0)).collect();
    s.faces(photo, &faces);
    renew(&s.place, &s.accounts);
    let info = s.place.photos.info(&s.place.app, photo, true, &west());
    let sorted = ["Änne", "emma", "Oma", "Ömer", "Opa", "Zoe"];
    assert_eq!(info.unwrap().people, sorted);
}
