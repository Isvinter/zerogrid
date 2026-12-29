//! What the page sees: persons, groups and questions, and the faces on a photo.

use super::*;
use crate::faces::tests::draw;

fn hit(id: Uuid, tour: bool) -> Value {
    json!({ "id": id, "tour": tour })
}

#[test]
fn the_page_sees_persons_groups_and_questions() {
    let setup = Setup::new();
    // Before anything was worked out there is what is known.
    let known = setup.photos_of(1, &[1])[0];
    let emma = setup.library().person_named(None, "Emma").unwrap();
    let said = [(known, Verdict::Is(emma))];
    setup.library().decide(None, &said).unwrap();
    assert!(setup.faces().who(None).is_none());
    assert_eq!(setup.overview()["persons"][0]["name"], "Emma");

    let (asked_on, asked) = setup.with_faces(2, &[maybe(1, 2)]);
    let mut group = setup.photos_of(2, &[3, 4, 5]);
    setup.renew();
    let seen = setup.overview();
    let person = json!({ "id": emma, "name": "Emma", "photos": 1, "face": known });
    assert_eq!(seen["persons"], json!([person]));
    assert_eq!(seen["ignored"], 0);
    group.sort();
    assert_eq!(seen["groups"].as_array().unwrap().len(), 1);
    assert_eq!(seen["groups"][0]["faces"], json!(group));
    assert_eq!(seen["groups"][0]["size"], 3);
    assert_eq!(seen["groups"][0]["examples"].as_array().unwrap().len(), 3);
    assert_eq!(seen["more_groups"], 0);
    let photo = hit(asked_on, true);
    let question = json!({ "face": asked[0], "person": emma, "photo": photo });
    assert_eq!(seen["questions"], json!([question]));
    assert_eq!(seen["more_questions"], 0);
}

#[test]
fn a_person_has_the_photos_that_are_shown() {
    let setup = Setup::new();
    let mut all = setup.photos_of(1, &[1, 5]);
    // The first content once more in the tour and in a folder.
    let path = setup.folder("a", &[1, 2, 3, 4]);
    setup.in_tour(1);
    for own in [2_u8, 3, 4] {
        let content = photo_library::print_of(&draw(&path, own)).unwrap();
        all.extend(setup.found_on(&content, &[same(1, own.into())]));
    }
    // One was chosen by hand, and is on no photo of Base.
    let elsewhere = setup.library().add_face(None, &[9; 32], &same(1, 9));
    all.push(elsewhere.unwrap());
    setup.name(&all, &[], "Emma");
    let photos = || setup.overview()["persons"][0]["photos"].clone();
    assert_eq!(photos(), 5);
    // Gone from the disk, it is no photo any more; the face stays.
    fs::remove_file(path.join("IMG-20240504-WA0001.jpg")).unwrap();
    crate::library::tests::read_all(&setup.place, &setup.accounts);
    assert_eq!(photos(), 4);
    assert_eq!(setup.found().len(), 6);
}

#[test]
fn a_question_has_the_photo_that_a_search_shows() {
    let setup = Setup::new();
    let known = setup.photos_of(1, &[1])[0];
    let path = setup.folder("a", &[2, 3]);
    let content = |photo| photo_library::print_of(&draw(&path, photo)).unwrap();
    // In a folder and the tour, only in a folder, nowhere, and in the tour without
    // its file.
    let both = setup.in_tour(2);
    let faces = [2, 3].map(|photo| {
        let found = [maybe(1, usize::from(photo))];
        setup.found_on(&content(photo), &found)[0]
    });
    let nowhere = setup.library().add_face(None, &[9; 32], &maybe(1, 9));
    let nowhere = nowhere.unwrap();
    let (away, asked) = setup.with_faces(4, &[maybe(1, 4)]);
    fs::remove_file(setup.place.app.photo_file(away).unwrap()).unwrap();
    setup.name(&[known], &[], "Emma");
    setup.renew();
    let seen = setup.overview();
    let questions = seen["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 4);
    let photo_of = |face: Uuid| {
        let one = questions.iter().find(|q| q["face"] == json!(face));
        one.unwrap()["photo"].clone()
    };
    let in_folder = setup.library().content_with(None, &content(3)).unwrap();
    assert_eq!(photo_of(faces[0]), hit(both, true));
    assert_eq!(photo_of(faces[1]), hit(in_folder.unwrap().id, false));
    assert_eq!(photo_of(nowhere), json!(null));
    assert_eq!(photo_of(asked[0]), json!(null));

    // The same as in a search over all, whatever the rules there are.
    let all = json!({
        "text": "", "shows": null, "source": "all", "years": null, "month": null
    });
    let query = serde_json::from_value(all).unwrap();
    let zone = jiff::tz::TimeZone::UTC;
    let found = setup.photos().find(&setup.place.app, &query, &zone);
    let found = json_of(found.unwrap());
    let months = found["months"].as_array().unwrap().iter();
    let hits = months.flat_map(|month| month["photos"].as_array().unwrap());
    let hits: Vec<&Value> = hits.collect();
    assert_eq!(hits.len(), 3);
    for face in faces {
        assert!(hits.contains(&&photo_of(face)));
    }
}

#[test]
fn not_more_is_shown_than_can_be_answered() {
    let setup = Setup::new();
    let many = |of: &dyn Fn(usize) -> NewFace, from: usize, count: usize| {
        (from..from + count).map(of).collect::<Vec<_>>()
    };
    for photo in 1..=3 {
        setup.with_faces(photo, &many(&|who| same(who, who), 1, 23));
    }
    let known = setup.with_faces(4, &many(&|who| same(who, who), 100, 43)).1;
    // The later ones are the likeliest.
    let may_be = |who| NewFace {
        print: like(who, 0.30 + 0.0015 * (who - 100) as f32, who + 100),
        ..same(who, who)
    };
    let asked = setup.with_faces(5, &many(&may_be, 100, 43)).1;
    for (face, name) in known.iter().zip(100..) {
        let person = setup.library().person_named(None, &format!("{name}"));
        let said = [(*face, Verdict::Is(person.unwrap()))];
        setup.library().decide(None, &said).unwrap();
    }
    setup.renew();
    let seen = setup.overview();
    let count = |what: &str| seen[what].as_array().unwrap().len();
    assert_eq!((count("groups"), &seen["more_groups"]), (20, &json!(3)));
    assert_eq!(
        (count("questions"), &seen["more_questions"]),
        (40, &json!(3))
    );
    assert_eq!(seen["questions"][0]["face"], json!(asked[42]));
    assert_eq!(seen["questions"][39]["face"], json!(asked[3]));
    assert_eq!(count("persons"), 43);
}

#[test]
fn persons_come_by_photos_then_by_name_with_a_good_picture() {
    let setup = Setup::new();
    let wide = |who, own, width_px| NewFace {
        width_px,
        ..same(who, own)
    };
    let on = |photo, faces: &[NewFace]| setup.with_faces(photo, faces).1;
    let first = on(1, &[wide(1, 1, 90), wide(2, 1, 60), wide(3, 1, 60)]);
    let no_picture = NewFace {
        picture: Vec::new(),
        ..wide(1, 2, 300)
    };
    let second = on(2, &[no_picture, wide(1, 12, 50)]);
    // Larger, but only Base says that it is her.
    on(3, &[wide(1, 3, 200)]);
    setup.name(&[first[0], second[0], second[1]], &[], "Oma");
    setup.name(&first[1..2], &[], "opa");
    setup.name(&first[2..], &[], "Emma");
    setup.library().person_named(None, "Zoe").unwrap();
    setup.renew();
    let seen = setup.overview();
    let persons = seen["persons"].as_array().unwrap().iter();
    let persons: Vec<_> = persons
        .map(|p| (&p["name"], &p["photos"], &p["face"]))
        .collect();
    let wanted = [
        (json!("Oma"), json!(3), json!(first[0])),
        (json!("Emma"), json!(1), json!(first[2])),
        (json!("opa"), json!(1), json!(first[1])),
        (json!("Zoe"), json!(0), json!(null)),
    ];
    let wanted: Vec<_> = wanted.iter().map(|(a, b, c)| (a, b, c)).collect();
    assert_eq!(persons, wanted);
}

#[test]
fn the_faces_on_a_photo_say_who_they_are() {
    let setup = Setup::new();
    let known = setup.photos_of(1, &[1])[0];
    let stranger = setup.photos_of(3, &[2])[0];
    let on_it = [same(3, 5), maybe(2, 15), same(9, 25), same(1, 35)];
    let (media, faces) = setup.with_faces(5, &on_it);
    let omas = setup.photos_of(2, &[6])[0];
    let emma = setup.name(&[known], &[], "Emma");
    let oma = setup.name(&[omas], &[faces[2]], "Oma");
    setup.say(Whom::Ignored, &[stranger], &[], None).unwrap();
    setup.renew();
    let person = |id: Uuid, name: &str| json!({ "id": id, "name": name });
    let wanted = [
        (json!(null), json!("sure"), true, false),
        (person(oma, "Oma"), json!("unsure"), false, false),
        (json!(null), json!(null), false, true),
        (person(emma, "Emma"), json!("sure"), false, false),
    ];
    let seen = setup.on(media, true).unwrap();
    let seen = seen.as_array().unwrap();
    assert_eq!(seen.len(), 4);
    for ((seen, face), (person, standing, ignored, said)) in seen.iter().zip(&faces).zip(wanted) {
        assert_eq!(seen["face"], json!(face));
        assert_eq!((&seen["person"], &seen["standing"]), (&person, &standing));
        assert_eq!(
            (&seen["ignored"], &seen["said"]),
            (&json!(ignored), &json!(said))
        );
    }
    let area: [f32; 4] = serde_json::from_value(seen[1]["area"].clone()).unwrap();
    assert_eq!(area, [0.1, 0.2, 0.1, 0.1]);

    let emmas = setup.in_tour(1);
    let seen = setup.on(emmas, true).unwrap();
    assert_eq!(seen[0]["standing"], "confirmed");
    assert_eq!(seen[0]["said"], true);
    // The same content in a folder, after one without a face.
    setup.folder("a", &[1, 7]);
    let photos = setup.library().photos(None).unwrap();
    let faces = photos.iter().map(|photo| {
        let seen = setup.on(photo.id, false).unwrap();
        seen.as_array().unwrap().len()
    });
    assert_eq!(faces.collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn photos_of_others_have_no_faces() {
    let (place, _) = Place::signed_in("people-photos");
    let setup = Setup::of(place);
    // Photos of a tour that were not read yet have none.
    let unread = setup.place.app.tour_photos().unwrap().photos.remove(0).0;
    assert_eq!(setup.on(unread.media, true).unwrap(), json!([]));
    let (media, _) = setup.with_faces(1, &[same(1, 1)]);
    let folder = setup.folder("a", &[2]);
    let library = setup.library();
    let mine = library.photos(ALEX_OF).unwrap()[0].id;
    assert_eq!(setup.on(mine, false).unwrap(), json!([]));
    let on = |id, tour| code(setup.on(id, tour));
    // Asked for as the other kind.
    assert_eq!(
        (on(mine, true), on(media, false)),
        ("not_found", "not_found")
    );
    assert_eq!(on(Uuid::from_u128(77), true), "not_found");
    let theirs = library.add_folder(None, &folder).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    library
        .read_folder(None, theirs, &[], &stop, &|_| {})
        .unwrap();
    assert_eq!(on(library.photos(None).unwrap()[0].id, false), "not_found");
    fs::remove_dir_all(&setup.place.dir).unwrap();
}

#[test]
fn nothing_is_shown_of_an_account_that_was_closed_meanwhile() {
    let (place, _) = Place::signed_in("people-late");
    let setup = Setup::of(place);
    let (media, _) = setup.with_faces(1, &[same(1, 1)]);
    let (photos, app, accounts) = (setup.photos(), &setup.place.app, &setup.accounts);
    let lock = || setup.switch(App::lock);
    let unlock = || setup.switch(|app| app.unlock(ALEX, PASSWORD).map(drop));
    let seen = photos.people_while(app, accounts, lock);
    assert_eq!(code(seen.map(drop)), "busy");
    let seen = photos.people(app, accounts);
    assert_eq!(code(seen.map(drop)), "not_signed_in");
    unlock();
    let seen = photos.people_on_while(app, accounts, media, true, lock);
    assert_eq!(code(seen.map(drop)), "busy");
    assert_eq!(code(setup.on(media, true)), "not_signed_in");
    unlock();
    assert_eq!(setup.on(media, true).unwrap().as_array().unwrap().len(), 1);
    fs::remove_dir_all(&setup.place.dir).unwrap();
}
