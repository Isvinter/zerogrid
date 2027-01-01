//! A finished review: its pages, its PDF and who gets them.

use std::cell::Cell;

use image::GenericImageView;
use tauri::http::{Response, Uri, header};

use super::super::pages::answer;
use super::*;

fn get(year: &Year, scope: &dyn Fn() -> Scope, path: &str) -> Response<Vec<u8>> {
    let uri: Uri = format!("review://localhost/{path}").parse().unwrap();
    let answer = answer(year.reviews(), scope, &uri);
    assert_eq!(
        answer.headers()[header::CACHE_CONTROL],
        "no-store",
        "{path}"
    );
    answer
}

#[test]
fn an_open_review_has_its_pages() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let open = json_of(year.open(id));
    let (entry, made) = (&open["entry"], &open["made"]);
    assert_eq!(
        (&entry["stage"], &open["list"]),
        (&json!("finished"), &json!(null))
    );
    assert_eq!(entry["cover"], made["pages"][0]["key"]);
    let pages = made["pages"].as_array().unwrap();
    assert_eq!(entry["pages"], json!(pages.len()));
    assert_eq!(pages[0]["name"], "Deckblatt");
    assert_eq!(pages[1]["name"], "Das Jahr in Zahlen");
    // The drawn photos are small.
    assert!(pages[0]["coarse"][0].as_u64().unwrap() < 150);
    assert_eq!(made["size"], json!({ "width": 297.0, "height": 210.0 }));
    let blank = made["blank_pages"].as_u64().unwrap() as usize;
    assert!(blank < 4 && (pages.len() + blank).is_multiple_of(4));
    let text = open.to_string();
    assert!(!text.contains("IMG-") && !text.contains(year.s.place.dir.to_str().unwrap()));
}

#[test]
fn pages_are_served_to_their_owner_only() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let mine: &dyn Fn() -> Scope = &|| NOBODY;
    let open = json_of(year.open(id));
    let pages = open["made"]["pages"].as_array().unwrap();
    for page in [0, pages.len() - 1] {
        let key = pages[page]["key"].as_str().unwrap();
        let answer = get(&year, mine, &format!("{id}/page/{page}?k={key}&w=400"));
        assert_eq!(answer.status(), 200);
        let (width, height) = image::load_from_memory(answer.body()).unwrap().dimensions();
        assert!(width.abs_diff(400) <= 1 && height.abs_diff(283) <= 1);
    }
    let draft = year.composed();
    for path in [
        format!("{id}/page/{}", pages.len()),
        // No page looks like that.
        format!("{id}/page/1?k=x&w=400"),
        format!("{id}/page/-1"),
        format!("{id}/photo/0"),
        format!("{id}/0"),
        format!("{id}/state.json"),
        format!("{draft}/page/0"),
        format!("{}/page/0", Uuid::now_v7()),
    ] {
        assert_eq!(get(&year, mine, &path).status(), 404, "{path}");
    }
    let first = format!("{id}/page/0");
    for scope in [KIM, OF_ALEX, Scope::Nobody] {
        assert_eq!(get(&year, &|| scope, &first).status(), 404);
    }
    // Another account was opened while it was drawn.
    let asked = Cell::new(0);
    let scope = || {
        asked.set(asked.get() + 1);
        if asked.get() == 1 { NOBODY } else { KIM }
    };
    assert_eq!(get(&year, &scope, &first).status(), 404);
}

#[test]
fn a_pdf_is_saved_to_look_at_and_for_a_printer() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let made = year.open(id).made.unwrap();
    let out = tempfile::tempdir().unwrap();
    let save = |scope: Scope, print, to: &Path| year.reviews().save_pdf(&|| scope, id, print, to);
    let file = out.path().join("rueckblick");
    let saved = save(NOBODY, false, &file).unwrap();
    assert_eq!(saved.pages, made.pages.len());
    assert!(saved.coarse.iter().any(|(page, _)| page == "Deckblatt"));
    let bytes = fs::read(out.path().join("rueckblick.pdf")).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    assert_eq!(code(save(NOBODY, true, &file)), "exists");
    let print = save(NOBODY, true, &out.path().join("druck.pdf")).unwrap();
    assert_eq!(print.pages, made.pages.len() + made.blank_pages);
    let inside = year.s.place.dir.join("x.pdf");
    assert_eq!(code(save(NOBODY, false, &inside)), "in_data_folder");
    for (scope, wanted) in [(KIM, "not_found"), (Scope::Nobody, "not_signed_in")] {
        let to = out.path().join("other.pdf");
        assert_eq!(code(save(scope, false, &to)), wanted);
        assert!(!to.exists());
    }
}

#[test]
fn no_pdf_is_saved_for_an_account_that_is_gone_meanwhile() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let out = tempfile::tempdir().unwrap();
    let asked = Cell::new(0);
    let scope = || {
        asked.set(asked.get() + 1);
        if asked.get() == 1 { NOBODY } else { KIM }
    };
    let to = out.path().join("x.pdf");
    assert_eq!(
        code(year.reviews().save_pdf(&scope, id, false, &to)),
        "not_found"
    );
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}

#[test]
fn others_can_do_nothing_with_it() {
    let year = Year::new();
    let id = year.composed();
    let reviews = year.reviews();
    for (scope, wanted) in [
        (KIM, "not_found"),
        (OF_ALEX, "not_found"),
        (Scope::Nobody, "not_signed_in"),
    ] {
        assert_eq!(code(reviews.begin(scope, id, &MUCH)), wanted);
        assert_eq!(code(reviews.change_list(scope, id, &MUCH)), wanted);
        assert_eq!(code(reviews.delete(scope, id)), wanted);
        assert_eq!(code(reviews.review(scope, id)), wanted);
        assert!(reviews.overview(scope).reviews.is_empty());
        assert_eq!(reviews.count(scope), 0);
    }
    assert!(!year.s.place.books.making().is_busy());
    reviews.delete(year.scope(), id).unwrap();
    assert!(reviews.gathered.of(year.scope(), id).is_none());
    assert_eq!(reviews.count(year.scope()), 0);
    assert_eq!(code(reviews.open(&year.sources(), id)), "not_found");
}
