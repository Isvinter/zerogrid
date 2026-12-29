use std::fs;

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{PASSWORD, Place};
use crate::library::find::tests::Setup;
use crate::media::ffmpeg_available;
use crate::media::tests::jpeg_size;

fn get(s: &Setup, path: &str) -> Response<Vec<u8>> {
    get_part(s, path, None)
}

fn get_part(s: &Setup, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let uri = format!("library://localhost/{path}").parse().unwrap();
    answer(&s.place.app, &s.place.photos, &uri, range, TOOLS)
}

fn mime(response: &Response<Vec<u8>>) -> &str {
    response.headers()[header::CONTENT_TYPE].to_str().unwrap()
}

macro_rules! needs_ffmpeg {
    () => {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

#[test]
fn a_photo_is_served_as_it_is() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["1.jpg"]);
    let file = path.join("1.jpg");
    let (id, bytes) = (s.id(&file), fs::read(&file).unwrap());
    let whole = get(&s, &id.to_string());
    assert_eq!(
        (whole.status(), mime(&whole)),
        (StatusCode::OK, "image/jpeg")
    );
    assert_eq!(whole.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    assert_eq!(*whole.body(), bytes);
    assert_eq!(
        whole.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    let part = get_part(&s, &id.to_string(), Some("bytes=2-5"));
    assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.body(), &bytes[2..=5]);
    // Nothing but a bare ID is a request.
    for odd in ["", "x", &format!("{id}/x"), &format!("../{id}"), "a/1.jpg"] {
        assert_eq!(get(&s, odd).status(), StatusCode::NOT_FOUND, "{odd}");
    }
    // Photos of tours come from elsewhere.
    let tour = s.of_tour("tour", None);
    assert_eq!(get(&s, &tour.to_string()).status(), StatusCode::NOT_FOUND);
}

#[test]
fn a_file_that_changed_is_not_served_but_its_small_picture_is() {
    needs_ffmpeg!();
    let s = Setup::new();
    let (_, path) = s.folder("a", &["1.jpg"]);
    let file = path.join("1.jpg");
    let id = s.id(&file);
    fs::write(&file, "something private").unwrap();
    assert_eq!(get(&s, &id.to_string()).status(), StatusCode::NOT_FOUND);
    fs::remove_dir_all(&path).unwrap();
    assert_eq!(get(&s, &id.to_string()).status(), StatusCode::NOT_FOUND);
    let small = get(&s, &format!("{id}?thumb"));
    assert_eq!(
        (small.status(), mime(&small)),
        (StatusCode::OK, "image/jpeg")
    );
    assert!(jpeg_size(small.body()).0 > 0);
    assert!(small.headers().get(header::CACHE_CONTROL).is_none());
    // Without one there is none.
    let print = s.place.photos.library().unwrap().photos(None).unwrap()[0].print;
    let preview = s.place.photos.library().unwrap().preview(&print);
    fs::write(&preview, b"").unwrap();
    assert_eq!(
        get(&s, &format!("{id}?thumb")).status(),
        StatusCode::NOT_FOUND
    );
    fs::remove_file(&preview).unwrap();
    assert_eq!(
        get(&s, &format!("{id}?thumb")).status(),
        StatusCode::NOT_FOUND
    );
}

#[test]
fn photos_of_others_are_never_served() {
    needs_ffmpeg!();
    let (place, accounts) = Place::signed_in("library-media");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let (_, path) = s.folder("a", &["1.jpg"]);
    let mine = s.id(&path.join("1.jpg"));
    let library = s.place.photos.library().unwrap();
    let kim = Some(Uuid::from_u128(0xb2));
    let folder = library.add_folder(kim, &path).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    library
        .read_folder(kim, folder, &[], &stop, &|_| {})
        .unwrap();
    let theirs = library.photos(kim).unwrap()[0].id;
    let both =
        |id: Uuid| [format!("{id}"), format!("{id}?thumb")].map(|path| get(&s, &path).status());
    assert_eq!(both(mine), [StatusCode::OK; 2]);
    assert_eq!(both(theirs), [StatusCode::NOT_FOUND; 2]);
    s.switch(|app| app.lock());
    assert_eq!(both(mine), [StatusCode::NOT_FOUND; 2]);
    s.switch(|app| app.unlock(ALEX, PASSWORD));
    assert_eq!(both(mine), [StatusCode::OK; 2]);
    s.place.photos.library().unwrap().delete_of(ALEX).unwrap();
    assert_eq!(both(mine), [StatusCode::NOT_FOUND; 2]);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn an_account_that_goes_while_a_photo_is_read_takes_it_along() {
    let (place, accounts) = Place::signed_in("library-media-late");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let (_, path) = s.folder("a", &["1.jpg"]);
    let id = s.id(&path.join("1.jpg"));
    let made = |meanwhile: &dyn Fn()| {
        serve_own(&s.place.app, &s.place.photos, id, |_, _, _| {
            meanwhile();
            Ok(Some(response(StatusCode::OK, "image/jpeg", vec![1])))
        })
    };
    assert_eq!(made(&|| {}).status(), StatusCode::OK);
    let locked = made(&|| s.switch(|app| app.lock()));
    assert_eq!(locked.status(), StatusCode::NOT_FOUND);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn heic_becomes_jpeg_and_nothing_is_kept_of_it() {
    needs_ffmpeg!();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic/tiled-rotated.heic");
    let s = Setup::new();
    let (_, path) = s.folder("a", &["1.jpg"]);
    fs::copy(&fixture, path.join("2.jpg")).unwrap();
    crate::library::tests::read_all(&s.place, &s.accounts);
    let id = s.id(&path.join("2.jpg"));
    let view = get(&s, &id.to_string());
    assert_eq!((view.status(), mime(&view)), (StatusCode::OK, "image/jpeg"));
    assert_eq!(jpeg_size(view.body()), (100, 144));
    assert_eq!(
        view.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert!(!s.place.dir.join("media-cache").exists());
    // Without the tool there is no picture, and no path in the answer.
    let uri = format!("library://localhost/{id}").parse().unwrap();
    let tools = Tools {
        ffmpeg: "/nowhere/ffmpeg",
        ..TOOLS
    };
    let none = answer(&s.place.app, &s.place.photos, &uri, None, tools);
    assert_eq!(none.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
