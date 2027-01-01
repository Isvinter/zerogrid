//! The pictures of a book that changes while the page asks for them.

use tauri::http::{Response, Uri};

use super::super::super::pages::answer;
use super::*;

fn get(year: &Year, scope: Scope, path: &str) -> Response<Vec<u8>> {
    let uri: Uri = format!("review://localhost/{path}").parse().unwrap();
    answer(year.reviews(), &|| scope, &uri)
}

/// By the address the page would use.
fn picture(year: &Year, id: Uuid, open: &Value, at: usize) -> (u16, Vec<u8>) {
    let key = open["made"]["pages"][at]["key"].as_str().unwrap();
    let answer = get(year, NOBODY, &format!("{id}/page/{at}?k={key}&w=200"));
    (answer.status().as_u16(), answer.into_body())
}

#[test]
fn a_picture_is_never_that_of_another_page() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let first = year.opened(id);
    let all = |open: &Value| -> Vec<(u16, Vec<u8>)> {
        let pages = 0..order(open).len();
        pages.map(|at| picture(&year, id, open, at)).collect()
    };
    let before = all(&first);
    assert!(before.iter().all(|(status, _)| *status == 200));
    // The pages behind it move by one.
    let after = json!({ "insert_page": { "chapter": 0, "after": null } });
    let now = year.change(id, after);
    let asked_late = all(&first);
    for (at, page) in order(&first).into_iter().enumerate() {
        let key_now = &super::page(&now, page)["key"];
        match first["made"]["pages"][at]["key"] == *key_now {
            true => assert!(asked_late[at] == before[at], "{page}"),
            // What looked like that is nowhere any more.
            false => assert_eq!(asked_late[at].0, 404, "{page}"),
        }
    }
    assert!(all(&now).iter().all(|(status, _)| *status == 200));
    // The cover of the list of reviews may be of before a change.
    year.change(id, title("Für Oma"));
    let cover = picture(&year, id, &first, 0);
    assert!(cover.0 == 200 && cover.1 != before[0].1);
    // Who names no key wants what is there now.
    let path = format!("{id}/page/4?w=200");
    assert_eq!(get(&year, NOBODY, &path).status(), 200);
}

#[test]
fn the_photos_of_a_book_are_there_for_its_account() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let photo = on(&year.opened(id), "cover")[0]
        .as_str()
        .unwrap()
        .to_owned();
    let whole = get(&year, NOBODY, &format!("{id}/photo/{photo}"));
    let small = get(&year, NOBODY, &format!("{id}/photo/{photo}?thumb"));
    assert!(whole.status() == 200 && small.status() == 200);
    assert!(image::load_from_memory(whole.body()).is_ok());
    assert!(image::load_from_memory(small.body()).is_ok());
    // Another one is none of the book, even if a copy of it lies there.
    let other = year.s.of_tour("other", None);
    let copies = year.reviews().store.folder(id).join("photos");
    let copy = |photo: &str| copies.join(format!("{photo}.jpg"));
    fs::copy(copy(&photo), copy(&other.to_string())).unwrap();
    for path in [
        format!("{id}/photo/{other}"),
        format!("{id}/photo/../state.json"),
        format!("{id}/photo/{photo}/x"),
        format!("{}/photo/{photo}", Uuid::now_v7()),
    ] {
        assert_eq!(get(&year, NOBODY, &path).status(), 404, "{path}");
    }
    for scope in [KIM, OF_ALEX, Scope::Nobody] {
        for kind in ["photo", "page"] {
            let which = if kind == "photo" { &*photo } else { "0" };
            let path = format!("{id}/{kind}/{which}");
            assert_eq!(get(&year, scope, &path).status(), 404);
        }
    }
}
