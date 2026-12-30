//! The `calendar` scheme.

use std::cell::Cell;

use image::GenericImageView;
use tauri::http::{Response, Uri, header};

use super::super::pages::answer;
use super::*;

fn get(year: &Year, scope: &dyn Fn() -> Scope, path: &str) -> Response<Vec<u8>> {
    let uri: Uri = format!("calendar://localhost/{path}").parse().unwrap();
    let answer = answer(year.calendars(), scope, &uri);
    // Also a refusal is not kept: it may be another one with the next account.
    assert_eq!(
        answer.headers()[header::CACHE_CONTROL],
        "no-store",
        "{path}"
    );
    answer
}

fn size(answer: &Response<Vec<u8>>) -> (u32, u32) {
    assert_eq!(
        (answer.status().as_u16(), &answer.headers()["content-type"]),
        (200, &"image/jpeg".parse().unwrap())
    );
    image::load_from_memory(answer.body()).unwrap().dimensions()
}

#[test]
fn pages_and_photos_are_served_to_their_owner_only() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let mine: &dyn Fn() -> Scope = &|| NOBODY;
    let calendar = year.calendars().calendar(NOBODY, id).unwrap();
    let photo = calendar.cover.photo.unwrap();
    for page in [0, 12] {
        let (width, height) = size(&get(&year, mine, &format!("{id}/page/{page}?k=x&w=400")));
        assert!(
            width.abs_diff(400) <= 1 && height.abs_diff(283) <= 1,
            "{width} {height}"
        );
    }
    let whole = size(&get(&year, mine, &format!("{id}/photo/{photo}")));
    let small = size(&get(&year, mine, &format!("{id}/photo/{photo}?thumb")));
    assert!(small.0 <= whole.0 && small.1 <= whole.1);

    let unknown = Uuid::now_v7();
    let good = [format!("{id}/page/0"), format!("{id}/photo/{photo}")];
    let bad = [
        format!("{id}/page/13"),
        format!("{id}/page/-1"),
        format!("{id}/page/0/x"),
        format!("{id}/photo/{unknown}"),
        format!("{id}/photo/..%2Fcalendar.json"),
        format!("{id}/state.json"),
        format!("{unknown}/page/0"),
        String::new(),
    ];
    for path in &bad {
        assert_eq!(get(&year, mine, path).status(), 404, "{path}");
    }
    for path in good.iter().chain(&bad) {
        for scope in [KIM, OF_ALEX, Scope::Nobody] {
            assert_eq!(get(&year, &|| scope, path).status(), 404, "{path}");
        }
    }
}

#[test]
fn a_page_drawn_for_an_account_that_went_is_not_given_out() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let asked = Cell::new(0);
    let scope = || {
        asked.set(asked.get() + 1);
        if asked.get() == 1 { NOBODY } else { KIM }
    };
    assert_eq!(
        get(&year, &scope, &format!("{id}/page/1?w=300")).status(),
        404
    );
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_page_is_drawn_once_and_anew_when_it_changes() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let mine: &dyn Fn() -> Scope = &|| NOBODY;
    let status = |path: &str| get(&year, mine, &format!("{id}/{path}")).status().as_u16();
    assert_eq!(status("page/1?w=300"), 200);
    // Without its photos it can only come from memory, by the width too.
    fs::remove_dir_all(year.calendars().store.folder(id).join("photos")).unwrap();
    assert_eq!((status("page/1?w=300"), status("page/1?w=320")), (200, 500));
    let holidays = Holidays {
        land: Some(core_book::calendar::Land::Bayern),
        ..Holidays::default()
    };
    let calendars = year.calendars();
    calendars
        .set_days(NOBODY, id, holidays, Default::default())
        .unwrap();
    assert_eq!(status("page/1?w=300"), 500);
}
