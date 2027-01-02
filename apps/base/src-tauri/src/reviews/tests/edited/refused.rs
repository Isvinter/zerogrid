//! Changes that are refused: nothing changed then, and nothing private is told.

use core_app::App;

use super::*;

/// What no error, and nothing that is logged of one, may tell.
const PRIVATE: [&str; 6] = ["media", "IMG-", "photos/", "Geheim", "Emma", "Schnee"];

#[track_caller]
fn refused(year: &Year, id: Uuid, edit: Value) -> &'static str {
    let error = year.try_change(id, edit).unwrap_err();
    let told = format!("{error:?}");
    let dir = year.s.place.dir.to_str().unwrap();
    let all = PRIVATE.iter().copied().chain([dir]);
    for private in all {
        assert!(!told.contains(private), "{told}");
    }
    error.code
}

#[test]
fn what_cannot_be_done_has_a_code() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, before) = year.made_with_one();
    let refused = |edit| refused(&year, id, edit);
    // A line has 80 characters, a text 600.
    let long = |chars| "ß".repeat(chars);
    let texts = |chars: usize| {
        let line = long(chars);
        [
            json!({ "title": line }),
            json!({ "below": line }),
            json!({ "chapter_title": { "chapter": 0, "title": line } }),
            json!({ "place": { "chapter": 0, "page": 0, "place": line } }),
        ]
    };
    let long_text = |chars| json!({ "chapter_text": { "chapter": 0, "text": long(chars) } });
    let too_long = texts(81).into_iter().map(|edit| (edit, 80));
    for (edit, most) in too_long.chain([(long_text(601), 600)]) {
        let error = year.try_change(id, edit).unwrap_err();
        assert_eq!((error.code, error.most), ("review_too_long", Some(most)));
    }
    for edit in texts(80).into_iter().chain([long_text(600)]) {
        year.change(id, edit);
        year.undo(id);
    }

    // A page, a field and a chapter there are not.
    let photo = on(&before, "c0-p0")[0].clone();
    for edit in [
        count(0, 0, 5),
        count(9, 0, 1),
        json!({ "remove_page": { "chapter": 0, "page": 7 } }),
        json!({ "hide": { "page": "cover", "hidden": true } }),
        json!({ "chapter_text": { "chapter": 2, "text": "Ein Monat hat keinen." } }),
        put(json!("map"), 0, uuid(&photo)),
    ] {
        assert_eq!(refused(edit), "review_not_in_book");
    }
    // Another photo stands there by now.
    let mut old = put(json!("cover"), 0, uuid(&photo));
    old["photo"]["seen"] = json!(Uuid::now_v7());
    assert_eq!(refused(old), "review_changed");
    let old = json!({ "leave_out": { "chapter": 0, "page": 0, "field": 0, "seen": null } });
    assert_eq!(refused(old), "review_changed");
    let wide = json!({ "crop": { "photo": photo, "crop": { "x": 7.0, "y": 0.5 } } });
    assert_eq!(refused(wide), "review_crop");
    let next = json!({ "next_cut": { "chapter": 1, "page": 0 } });
    assert_eq!(refused(next), "review_no_other");
    assert_eq!(year.opened(id), before);

    let proposal = year.reviews().store.folder(id).join("proposal.json");
    fs::write(proposal, b"{").unwrap();
    let back = json!({ "as_proposed": { "page": photos(0, 0) } });
    assert_eq!(refused(back), "review_no_proposal");
    assert_eq!(refused(title(" ")), "review_no_proposal");
    // Nobody knows, but all else goes on.
    let open = year.change(id, title("neu"));
    assert_eq!(open["made"]["proposal_lost"], true);
    assert_eq!(page(&open, "c0-p0")["actions"]["as_proposed"], Value::Null);
    let title = text(&open, "cover", "title");
    assert_eq!(
        (&title["own"], &title["proposed"]),
        (&json!(false), &Value::Null)
    );
}

#[test]
fn a_photo_that_cannot_be_read_changes_nothing() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let before = year.opened(id);
    let broken = year.s.of_tour("broken", None);
    let file = year.s.place.app.photo_file(broken).unwrap();
    fs::write(&file, b"Emma").unwrap();
    let edit = || put(photos(0, 0), 0, broken);
    assert_eq!(refused(&year, id, edit()), "review_photo");
    fs::remove_file(file).unwrap();
    assert_eq!(refused(&year, id, edit()), "review_photo_gone");
    // Its folder is not connected.
    let (_, folder) = year.s.folder("b", &["Opa.jpg"]);
    let away = year.s.id(&folder.join("Opa.jpg"));
    fs::rename(&folder, folder.with_extension("away")).unwrap();
    let edit = put(photos(0, 0), 0, away);
    assert_eq!(refused(&year, id, edit), "review_photo_gone");
    assert_eq!(year.opened(id), before);
}

/// Changing, taking back, copying and reading of one that cannot be changed.
fn all(year: &Year, id: Uuid) -> [&'static str; 4] {
    let (reviews, scope) = (year.reviews(), year.scope());
    [
        code(year.try_change(id, title("neu"))),
        code(year.try_change(id, put(json!("cover"), 0, Uuid::now_v7()))),
        code(reviews.undo(scope, id)),
        code(reviews.copy(scope, id, "neu", &MUCH)),
    ]
}

#[test]
fn only_a_finished_review_is_changed() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, draft) = (year.made(), year.composed());
    assert_eq!(all(&year, draft), ["not_found"; 4]);
    year.begin(draft);
    assert_eq!(all(&year, draft), ["book_busy"; 4]);
    // Another one can be changed meanwhile.
    year.change(id, title("neu"));
    year.undo(id);
    year.reviews().end();
    assert_eq!(all(&year, draft), ["not_found"; 4]);
    // The book is there a moment before its run is over.
    let making = year.s.place.books.making();
    let what = crate::making::What::Review;
    making.free().unwrap().begin(what, id, None);
    assert_eq!(all(&year, id), ["book_busy"; 4]);
    making.end();
    year.reviews().delete(year.scope(), id).unwrap();
    assert_eq!(all(&year, id), ["not_found"; 4]);
}

/// Gives a review to another account.
pub(super) fn to_kim(year: &Year, id: Uuid) {
    let file = year.reviews().store.folder(id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    state["owner"] = json!(owner_of(KIM).unwrap());
    fs::write(file, state.to_string()).unwrap();
}

#[test]
fn a_review_of_another_account_is_not_there() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-change-others");
    let id = year.made();
    let file = year.reviews().store.folder(id).join("review.json");
    let before = fs::read(&file).unwrap();
    to_kim(&year, id);
    assert_eq!(all(&year, id), ["not_found"; 4]);
    year.s.switch(App::lock);
    assert_eq!(all(&year, id), ["not_signed_in"; 4]);
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(year.reviews().store.list(owner_of(KIM).unwrap()).len(), 1);
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

/// What is gathered for an older book then fails for another reason, which is not to be told.
#[test]
fn nothing_is_gathered_for_an_account_that_is_gone_meanwhile() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-change-gathering");
    let id = year.made_then();
    let before = year.files(id);
    let open = year.opened(id);
    let mut edit = exchange(&open, 1);
    see(&open, &mut edit);
    let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
    let (reviews, from) = (year.reviews(), year.sources());
    let gather = |scope: Scope, asked: &ReviewAsked| {
        year.s.switch(App::lock);
        from.gather(scope, asked, &year.s.place.dir)
    };
    let changed = reviews.change_book_from((&from, &gather), id, edit, || {});
    assert_eq!(code(changed.map(json_of)), "account_changed");
    assert_eq!(year.files(id), before);
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

#[test]
fn nothing_is_changed_for_an_account_that_is_gone_meanwhile() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-change-switch");
    let id = year.made();
    let more = year.s.of_tour("more", Some("2025-06-01T10:00:00Z"));
    let folder = year.reviews().store.folder(id);
    let before = fs::read(folder.join("review.json")).unwrap();
    let copies = || fs::read_dir(folder.join("photos")).unwrap().count();
    let copies_before = copies();
    // While a new photo is read in.
    let edit = put(photos(0, 0), 0, more);
    let changed = year.change_while(id, edit.clone(), || year.s.switch(App::lock));
    assert_eq!(code(changed), "account_changed");
    assert_eq!(fs::read(folder.join("review.json")).unwrap(), before);
    assert_eq!(copies(), copies_before);
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    // Nor is one looked for that an account had before.
    let review = year.reviews().store.review(id).unwrap();
    let edit_of: ReviewEdit = serde_json::from_value(put(photos(0, 0), 0, more)).unwrap();
    let new = year
        .reviews()
        .new_photo(&year.sources(), KIM, &review, &edit_of);
    assert_eq!(code(new.map(|_| ())), "account_changed");
    // Also if it is open again by then, it is the same one.
    let back = || {
        year.s.switch(App::lock);
        year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    };
    let open = year.change_while(id, edit, back).unwrap();
    assert!(on(&open, "c0-p0").contains(&json!(more)));
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}
