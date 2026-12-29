//! Answers, taking them back, and all other changes.

use photo_library::Standing;
use photo_library::Verdict::{Is, IsNot};

use super::*;

#[test]
fn a_name_holds_for_what_was_seen_though_the_group_changed() {
    let setup = Setup::new();
    let faces = setup.photos_of(1, &[1, 2, 3, 4, 5]);
    setup.renew();
    assert_eq!(setup.overview()["groups"][0]["size"], 5);
    // The user looks at it, and the search goes on.
    let later = setup.photos_of(1, &[6])[0];
    setup.renew();
    assert_eq!(setup.overview()["groups"][0]["size"], 6);
    let emma = setup.name(&faces[..3], &faces[3..4], "Emma");
    let all = HashMap::from([
        (faces[0], vec![Is(emma)]),
        (faces[1], vec![Is(emma)]),
        (faces[2], vec![Is(emma)]),
        (faces[3], vec![IsNot(emma)]),
    ]);
    assert_eq!(setup.said(), all);
    let seen = setup.overview();
    assert_eq!(seen["persons"][0]["id"], json!(emma));
    assert_eq!(seen["persons"][0]["photos"], 3);
    // The rest follows by itself, but not who was taken out.
    setup.renew();
    assert_eq!(setup.standing(faces[4]), Some(Standing::Sure));
    assert_eq!(setup.standing(later), Some(Standing::Sure));
    assert_eq!(setup.standing(faces[3]), None);
    assert_eq!(setup.overview()["persons"][0]["photos"], 5);
    assert_eq!(setup.said(), all);
}

/// Emma is known, and may be on three more photos.
fn asked() -> (Setup, Uuid, [Uuid; 3]) {
    let setup = Setup::new();
    let known = setup.photos_of(1, &[1])[0];
    let one = |photo: u8| setup.with_faces(photo, &[maybe(1, photo.into())]).1[0];
    let faces = [2, 3, 4].map(one);
    let emma = setup.name(&[known], &[], "Emma");
    setup.renew();
    (setup, emma, faces)
}

fn open_questions(setup: &Setup) -> Vec<Uuid> {
    let seen = setup.overview();
    let questions = seen["questions"].as_array().unwrap().iter();
    let mut faces: Vec<Uuid> = questions
        .map(|question| serde_json::from_value(question["face"].clone()).unwrap())
        .collect();
    faces.sort();
    faces
}

#[test]
fn a_question_is_answered_with_yes_no_or_somebody_else() {
    let (setup, emma, [a, b, c]) = asked();
    assert_eq!(open_questions(&setup), [a, b, c]);
    let known = Whom::Known(emma);
    assert_eq!(setup.say(known, &[a], &[], None).unwrap(), emma);
    assert_eq!(open_questions(&setup), [b, c]);
    setup.say(known, &[], &[b], None).unwrap();
    assert_eq!(open_questions(&setup), [c]);
    let other = setup.say(Whom::Named("Oma"), &[c], &[], Some(emma));
    let oma = other.unwrap();
    assert!(open_questions(&setup).is_empty());
    let said = [a, b, c].map(|face| setup.is_of(face));
    assert_eq!(said[0], [Is(emma)]);
    assert_eq!(said[1], [IsNot(emma)]);
    assert_eq!(said[2], [Is(oma), IsNot(emma)]);
    setup.renew();
    assert!(open_questions(&setup).is_empty());
    assert_eq!(setup.standing(b), None);
}

#[test]
fn who_does_not_matter_is_not_asked_about_until_the_user_wants() {
    let setup = Setup::new();
    let faces = setup.photos_of(1, &[1, 2, 3, 4]);
    setup.renew();
    let ignored = setup.say(Whom::Ignored, &faces[..2], &faces[3..], None);
    let ignored = ignored.unwrap();
    assert_eq!(setup.is_of(faces[3]), [IsNot(ignored)]);
    setup.renew();
    let seen = setup.overview();
    // The third follows by likeness.
    assert_eq!(
        (&seen["ignored"], &seen["persons"]),
        (&json!(3), &json!([]))
    );
    setup.photos().unignore(&setup.accounts).unwrap();
    setup.renew();
    let seen = setup.overview();
    assert_eq!(seen["ignored"], 0);
    assert_eq!(seen["groups"][0]["size"], 4);
    assert!(setup.said().is_empty());
    // There is nobody left.
    setup.photos().unignore(&setup.accounts).unwrap();
}

#[test]
fn the_last_answer_can_be_taken_back_once() {
    let (setup, emma, [a, b, c]) = asked();
    setup.photos().unignore(&setup.accounts).unwrap();
    assert_eq!(code(setup.take_back()), "not_found");
    let before = setup.said();
    let persons = || setup.library().persons(None).unwrap().len();
    let answers: [&dyn Fn() -> CommandResult<Uuid>; 5] = [
        &|| setup.say(Whom::Known(emma), &[a], &[], None),
        &|| setup.say(Whom::Known(emma), &[], &[a], None),
        &|| setup.say(Whom::Named("Oma"), &[a, b], &[c], Some(emma)),
        &|| setup.say(Whom::Named("Emma"), &[a, b], &[c], None),
        &|| setup.say(Whom::Ignored, &[a], &[b], None),
    ];
    for answer in answers {
        answer().unwrap();
        assert_ne!(setup.said(), before);
        setup.take_back().unwrap();
        assert_eq!((setup.said(), persons()), (before.clone(), 1));
        assert_eq!(open_questions(&setup), [a, b, c]);
        assert_eq!(code(setup.take_back()), "not_found");
    }
    // Only the last one of several.
    answers[0]().unwrap();
    let first = setup.said();
    setup.say(Whom::Named("Oma"), &[b], &[], None).unwrap();
    setup.take_back().unwrap();
    assert_eq!(setup.said(), first);
    assert_eq!(code(setup.take_back()), "not_found");
}

#[test]
fn nothing_is_taken_back_after_another_change() {
    let (setup, emma, [a, b, _]) = asked();
    let (photos, accounts) = (setup.photos(), &setup.accounts);
    let changes: [&dyn Fn(); 4] = [
        &|| photos.undo(accounts, b).unwrap(),
        &|| assert_eq!(photos.rename_person(accounts, emma, "Emmi").unwrap(), emma),
        &|| photos.unignore(accounts).unwrap(),
        &|| photos.remove_person(accounts, emma).unwrap(),
    ];
    for change in changes {
        setup.say(Whom::Named("Oma"), &[a], &[], None).unwrap();
        change();
        let said = setup.said();
        assert_eq!(code(setup.take_back()), "not_found");
        assert_eq!(setup.said(), said);
    }
    // What failed changed nothing.
    setup.say(Whom::Named("Opa"), &[a], &[], None).unwrap();
    let nobody = Uuid::from_u128(77);
    assert_eq!(code(photos.undo(accounts, nobody)), "not_found");
    let failed = setup.say(Whom::Named("Emma"), &[nobody], &[], None);
    assert_eq!(code(failed), "not_found");
    setup.take_back().unwrap();
}

#[test]
fn all_that_was_said_of_a_face_can_be_undone() {
    let (setup, emma, [a, ..]) = asked();
    setup
        .say(Whom::Named("Oma"), &[a], &[], Some(emma))
        .unwrap();
    setup.photos().undo(&setup.accounts, a).unwrap();
    setup.lay_over();
    assert!(setup.is_of(a).is_empty());
    setup.renew();
    assert_eq!(setup.standing(a), Some(Standing::Unsure));
}

#[test]
fn a_new_name_that_somebody_has_makes_both_one() {
    let (setup, emma, [a, b, _]) = asked();
    let oma = setup.name(&[a, b], &[], "Oma");
    let (photos, accounts) = (setup.photos(), &setup.accounts);
    let rename = |person, name| photos.rename_person(accounts, person, name);
    assert_eq!(rename(emma, " Emmi ").unwrap(), emma);
    assert_eq!(rename(emma, "OMA").unwrap(), oma);
    setup.lay_over();
    let seen = setup.overview();
    assert_eq!(seen["persons"].as_array().unwrap().len(), 1);
    let person = &seen["persons"][0];
    assert_eq!(
        (&person["name"], &person["photos"]),
        (&json!("OMA"), &json!(3))
    );
    assert_eq!(code(rename(emma, "Emma")), "not_found");
    assert_eq!(code(rename(oma, "  ")), "person_name");
    photos.remove_person(accounts, oma).unwrap();
    setup.lay_over();
    assert_eq!(setup.overview()["persons"], json!([]));
    assert_eq!(setup.found().len(), 4);
    assert_eq!(code(photos.remove_person(accounts, oma)), "not_found");
}

#[test]
fn nothing_is_left_when_all_is_forgotten() {
    let (setup, _, [a, ..]) = asked();
    setup.name(&[a], &[], "Oma");
    let photos = setup.photos();
    let run = setup.begin();
    assert!(run.is_some());
    photos.forget_people(&setup.accounts).unwrap();
    let state = json_of(setup.state());
    assert_eq!(
        (&state["on"], &state["running"]),
        (&json!(false), &json!(null))
    );
    assert!(setup.faces().who(None).is_none());
    assert!(setup.found().is_empty() && setup.said().is_empty());
    assert_eq!(code(setup.take_back()), "not_found");
    let nothing = json!({
        "persons": [], "ignored": 0, "groups": [], "more_groups": 0,
        "questions": [], "more_questions": 0,
    });
    assert_eq!(setup.overview(), nothing);
}

#[test]
fn what_is_of_others_is_not_found() {
    let (place, _) = Place::signed_in("people-others");
    let setup = Setup::of(place);
    let mine = setup.photos_of(1, &[1])[0];
    let emma = setup.name(&[mine], &[], "Emma");
    let Scope::Owner(kim) = KIM else {
        unreachable!()
    };
    let library = setup.library();
    let (mut faces, mut persons) = (vec![Uuid::from_u128(77)], vec![Uuid::from_u128(77)]);
    for other in [None, Some(kim)] {
        library.set_faces_on(other, true).unwrap();
        faces.push(library.add_face(other, &[9; 32], &same(1, 1)).unwrap());
        persons.push(library.person_named(other, "Emma").unwrap());
    }
    let (photos, accounts) = (setup.photos(), &setup.accounts);
    let before = (setup.said(), library.persons(ALEX_OF).unwrap());
    for face in faces {
        for answer in [
            setup.say(Whom::Named("Oma"), &[face], &[], None),
            setup.say(Whom::Ignored, &[face], &[mine], None),
            setup.say(Whom::Known(emma), &[face], &[], None),
            setup.say(Whom::Known(emma), &[], &[face], None),
        ] {
            assert_eq!(code(answer), "not_found");
        }
        assert_eq!(code(photos.undo(accounts, face)), "not_found");
    }
    for person in persons {
        let yes = setup.say(Whom::Known(person), &[mine], &[], None);
        assert_eq!(code(yes), "not_found");
        let renamed = photos.rename_person(accounts, person, "Oma");
        assert_eq!(code(renamed), "not_found");
        assert_eq!(code(photos.remove_person(accounts, person)), "not_found");
    }
    let after = (setup.said(), library.persons(ALEX_OF).unwrap());
    assert!(after == before);
    assert!(library.verdicts(None).unwrap().is_empty());
    fs::remove_dir_all(&setup.place.dir).unwrap();
}

#[test]
fn the_account_stays_until_a_change_is_stored() {
    let (place, _) = Place::signed_in("people-change");
    let setup = Setup::of(place);
    let mine = setup.photos_of(1, &[1])[0];
    setup.name(&[mine], &[], "Emma");
    let (photos, accounts) = (setup.photos(), &setup.accounts);
    let during = photos.change_people(accounts, |_, owner, last| {
        assert!(owner == ALEX_OF && last.is_some());
        let place = &setup.place;
        let (done, changed) = crate::account::switch_with_books(
            accounts,
            &place.app,
            &place.books,
            &place.labels,
            photos,
            std::time::Duration::ZERO,
            App::lock,
        );
        assert_eq!((code(done), changed), ("busy", false));
        Ok(((), None))
    });
    during.unwrap();
    assert_eq!(setup.scope(), Scope::Owner(ALEX));

    // Nobody can say anything of it once it is closed.
    setup.name(&[mine], &[], "Oma");
    setup.switch(App::lock);
    let emma = Uuid::from_u128(1);
    for done in [
        photos.take_back(accounts),
        photos.undo(accounts, mine),
        photos.remove_person(accounts, emma),
        photos.rename_person(accounts, emma, "Opa").map(drop),
        photos.unignore(accounts),
        photos.forget_people(accounts),
    ] {
        assert_eq!(code(done), "not_signed_in");
    }
    // Nor take it back when it is open again.
    setup.switch(|app| app.unlock(ALEX, PASSWORD).map(drop));
    assert_eq!(code(setup.take_back()), "not_found");
    assert_eq!(setup.said().len(), 1);
    fs::remove_dir_all(&setup.place.dir).unwrap();
}

#[test]
fn persons_follow_a_sign_in_and_nothing_can_be_taken_back_after_it() {
    let (place, _) = Place::signed_in("people-claim");
    place.app.lock().unwrap();
    let library = place.photos.library().unwrap();
    library.set_faces_on(None, true).unwrap();
    let face = library.add_face(None, &[9; 32], &same(1, 1)).unwrap();
    // As before the first account.
    let nobodys = Place::new();
    let accounts = crate::library::tests::accounts_of(&nobodys.app);
    let named = Answer {
        whom: Whom::Named("Emma"),
        faces: &[face],
        others: &[],
        instead_of: None,
    };
    let emma = place.photos.answer(&accounts, &named).unwrap();
    assert_eq!(place.photos.person_count(MINE).unwrap(), 1);
    let (done, changed) = crate::account::switch_with_books(
        &accounts,
        &place.app,
        &place.books,
        &place.labels,
        &place.photos,
        std::time::Duration::ZERO,
        |app| app.unlock(ALEX, PASSWORD),
    );
    assert!(done.is_ok() && changed);
    assert_eq!(library.verdicts(ALEX_OF).unwrap()[&face], [Is(emma)]);
    assert_eq!(code(place.photos.take_back(&accounts)), "not_found");
    assert_eq!(place.photos.person_count(MINE).unwrap(), 0);
    let of_alex = place.photos.person_count(Scope::Owner(ALEX));
    assert_eq!(of_alex.unwrap(), 1);
    let nobody = place.photos.person_count(Scope::Nobody);
    assert_eq!(code(nobody), "not_signed_in");
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn persons_go_with_an_account_that_is_removed() {
    let (place, _) = Place::signed_in("people-remove");
    let setup = Setup::of(place);
    let mine = setup.photos_of(1, &[1])[0];
    setup.name(&[mine], &[], "Emma");
    let theirs = setup.library().person_named(None, "Oma").unwrap();
    let photos = setup.photos();
    setup.switch(|app| {
        let removed = crate::account::remove_account(app, photos, PASSWORD)?;
        removed.folders.unwrap();
        Ok(())
    });
    let library = setup.library();
    assert_eq!(library.person_count(ALEX_OF), Ok(0));
    assert!(library.faces(ALEX_OF).unwrap().is_empty());
    assert_eq!(library.persons(None).unwrap()[0].id, theirs);
    assert!(setup.faces().who(ALEX_OF).is_none() && setup.faces().last().is_none());
    fs::remove_dir_all(&setup.place.dir).unwrap();
}
