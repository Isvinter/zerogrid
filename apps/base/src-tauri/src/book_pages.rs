//! The `book` URI scheme: the pages of the books and the photos in them.
//!
//! ```text
//! book://localhost/<book>/part/<n>?k=<key>&w=<px>   a part as JPEG, `w` px wide
//! book://localhost/<book>/photo/<photo>             the copy of a photo
//! book://localhost/<book>/photo/<photo>?thumb       the same with at most 240 px
//! ```
//!
//! `<n>` counts the parts as `book_open` lists them: the front, each spread, the
//! back. `k` only makes the address of a changed part a new one; what is served
//! is always the part as it is now. Whatever is not in a book of the open
//! account is 404.

use core_book::{Book, Part, part_key, preview};
use core_storage::Scope;
use tauri::http::{Request, Response, Uri};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::account::Accounts;
use crate::books::Books;
use crate::page_pictures::{self, Found, parts_of};

pub const SCHEME: &str = "book";
const PAGE_MM: f32 = 297.0;
const MM_PER_INCH: f32 = 25.4;

/// The parts in the order they are read.
pub fn parts(book: &Book) -> Vec<Part> {
    let spreads = (0..book.spreads.len()).map(Part::Spread);
    let front = std::iter::once(Part::Cover);
    front.chain(spreads).chain([Part::Back]).collect()
}

/// Answers one request to the scheme. Blocking: reads files and draws.
pub fn respond(handle: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let accounts = handle.state::<Accounts>();
    let books = handle.state::<Books>();
    answer(&books, &|| accounts.scope(), request.uri())
}

fn answer(books: &Books, scope: &dyn Fn() -> Scope, uri: &Uri) -> Response<Vec<u8>> {
    page_pictures::answer(scope, |asked_by| picture(books, asked_by, uri))
}

fn picture(books: &Books, scope: Scope, uri: &Uri) -> Found {
    let (id, kind, which) = parts_of(uri)?;
    let book = books.book(scope, id).ok()?;
    let folder = books.store().folder(id);
    match kind {
        "part" => {
            let part = *parts(&book).get(which.parse::<usize>().ok()?)?;
            let across = match part {
                Part::Cover | Part::Back => PAGE_MM,
                Part::Spread(_) => 2.0 * PAGE_MM,
            };
            let pages = books.pages();
            Some(pages.page(id, part_key(&book, part), uri.query(), |width| {
                preview(&book, &folder, part, width as f32 * MM_PER_INCH / across)
            }))
        }
        "photo" => {
            let photo: Uuid = which.parse().ok()?;
            book.photos.get(&photo)?;
            page_pictures::photo(&folder, photo, uri.query())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use core_book::PHOTOS;
    use tauri::http::header;

    use super::*;
    use crate::books::tests::{KIM, Place};
    use crate::media::ffmpeg_available;
    use crate::media::tests::jpeg_size;

    const MINE: Scope = Scope::Unowned;

    fn get(place: &Place, scope: Scope, path: &str) -> Response<Vec<u8>> {
        let uri = format!("book://localhost/{path}").parse().unwrap();
        answer(&place.books, &|| scope, &uri)
    }

    #[test]
    fn pages_are_only_served_to_their_account() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let photo = *place
            .books
            .store()
            .book(id)
            .unwrap()
            .photos
            .keys()
            .next()
            .unwrap();
        for path in [format!("{id}/part/0?w=300"), format!("{id}/photo/{photo}")] {
            let served = get(&place, MINE, &path);
            assert_eq!(served.status(), 200, "{path}");
            assert_eq!(served.headers()[header::CONTENT_TYPE], "image/jpeg");
            assert_eq!(served.headers()[header::CACHE_CONTROL], "no-store");
            // Also although it was drawn before.
            for scope in [KIM, Scope::Nobody] {
                assert_eq!(get(&place, scope, &path).status(), 404, "{path}");
            }
            // Locked while it was drawn.
            let asked = Cell::new(false);
            let scope = || match asked.replace(true) {
                false => MINE,
                true => Scope::Nobody,
            };
            let uri = format!("book://localhost/{path}").parse().unwrap();
            let late = answer(&place.books, &scope, &uri);
            assert_eq!(late.status(), 404);
        }
    }

    #[test]
    fn what_is_not_in_the_book_is_not_there() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let parts = parts(&place.books.store().book(id).unwrap()).len();
        let other = Uuid::from_u128(1);
        // There, but not in the book.
        let photos = place.books.store().folder(id).join(PHOTOS);
        std::fs::write(photos.join(format!("{other}.jpg")), "x").unwrap();
        for path in [
            String::new(),
            format!("{id}"),
            format!("{id}/part/{parts}"),
            format!("{id}/part/-1"),
            format!("{id}/part/0/0"),
            format!("{id}/photo/{other}"),
            format!("{id}/photo/../state.json"),
            format!("{id}/state.json"),
            format!("{other}/part/0"),
        ] {
            assert_eq!(get(&place, MINE, &path).status(), 404, "{path}");
        }
        let last = format!("{id}/part/{}", parts - 1);
        assert_eq!(get(&place, MINE, &last).status(), 200);
    }

    #[test]
    fn a_photo_to_choose_from_is_small() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let photo = *place
            .books
            .store()
            .book(id)
            .unwrap()
            .photos
            .keys()
            .next()
            .unwrap();
        let copies = place.books.store().folder(id).join(PHOTOS);
        // That of the fixture is smaller than what is wanted.
        let copy = copies.join(format!("{photo}.jpg"));
        let large = get(&place, MINE, &format!("{id}/part/0?w=900"));
        std::fs::write(&copy, large.body()).unwrap();
        let path = format!("{id}/photo/{photo}");
        let whole = jpeg_size(get(&place, MINE, &path).body());
        let small = jpeg_size(get(&place, MINE, &format!("{path}?thumb")).body());
        assert!(whole.0.max(whole.1) > 240);
        assert_eq!(small.0.max(small.1), 240);
        let other = get(&place, KIM, &format!("{path}?thumb"));
        assert_eq!(other.status(), 404);
        std::fs::write(&copy, "no picture").unwrap();
        assert_eq!(get(&place, MINE, &format!("{path}?thumb")).status(), 500);
    }

    #[test]
    fn a_part_is_as_wide_as_asked_for_and_drawn_once() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let width = |part: usize, w: &str| {
            let served = get(&place, MINE, &format!("{id}/part/{part}?k=x&w={w}"));
            jpeg_size(served.body()).0
        };
        // The front, a spread and, too small, the back; rounded by a pixel.
        assert!(width(0, "400").abs_diff(400) <= 1);
        assert!(width(1, "900").abs_diff(900) <= 2);
        assert!(width(0, "7").abs_diff(200) <= 1);

        // Without its photos it can only come from memory, by the width too.
        std::fs::remove_dir_all(place.books.store().folder(id).join(PHOTOS)).unwrap();
        assert!(width(0, "400").abs_diff(400) <= 1);
        let new = get(&place, MINE, &format!("{id}/part/0?w=500"));
        assert_eq!(new.status(), 500);
        // A changed part is drawn anew, whatever key the page asks with.
        let store = place.books.store();
        store
            .change(id, |book| {
                book.title.edited = Some("Anders".into());
                Ok(())
            })
            .unwrap();
        let changed = get(&place, MINE, &format!("{id}/part/0?k=x&w=400"));
        assert_eq!(changed.status(), 500);
    }
}
