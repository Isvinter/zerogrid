//! The pictures of pages and photos that the `book`, the `calendar` and the `review`
//! scheme serve: only to their account, and never kept by the page.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use core_book::{BookError, PHOTOS, thumb};
use core_storage::Scope;
use tauri::http::{Response, StatusCode, Uri, header};
use uuid::Uuid;

use crate::media::{Slots, failure, response};

/// In pixels.
const WIDTHS: (u32, u32) = (200, 3000);
const USUAL_WIDTH: u32 = 1200;
const MOST_KEPT: usize = 60;

/// Each takes several processors and a lot of memory.
static DRAWING: Slots = Slots::new(2);
/// Many are asked for at once, and each is large before it is small.
static SHRINKING: Slots = Slots::new(4);

/// `None`: there is no such picture; `Some(None)`: it cannot be drawn.
pub type Found = Option<Option<Vec<u8>>>;

/// A book, a calendar or a review, the key of the page and the width of the picture.
type Key = (Uuid, String, u32);

/// The pictures drawn last, the latest at the end.
#[derive(Default)]
pub struct Pages(Mutex<VecDeque<(Key, Vec<u8>)>>);

impl Pages {
    fn get(&self, key: &Key) -> Option<Vec<u8>> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let at = kept.iter().position(|(known, _)| known == key)?;
        let found = kept.remove(at)?;
        let picture = found.1.clone();
        kept.push_back(found);
        Some(picture)
    }

    /// The page as wide as the query asks for it. `draw` gets the width, and is not
    /// called if the same picture was drawn a short while ago.
    pub fn page(
        &self,
        id: Uuid,
        key: String,
        query: Option<&str>,
        draw: impl FnOnce(u32) -> Result<Vec<u8>, BookError>,
    ) -> Option<Vec<u8>> {
        let width = width_of(query.unwrap_or_default());
        let key = (id, key, width);
        if let Some(kept) = self.get(&key) {
            return Some(kept);
        }
        let _slot = DRAWING.take();
        // Another request may have drawn it meanwhile.
        if let Some(kept) = self.get(&key) {
            return Some(kept);
        }
        // Without why: that would name the day.
        let drawn = draw(width).map_err(|_| eprintln!("error: a page cannot be drawn"));
        let drawn = drawn.ok()?;
        self.put(key, drawn.clone());
        Some(drawn)
    }

    fn put(&self, key: Key, picture: Vec<u8>) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push_back((key, picture));
        if kept.len() > MOST_KEPT {
            kept.pop_front();
        }
    }
}

/// The copy of a photo in the folder of a book or a calendar, which knows it; with
/// `?thumb` a small one.
pub fn photo(folder: &Path, photo: Uuid, query: Option<&str>) -> Found {
    let copy = folder.join(PHOTOS).join(format!("{photo}.jpg"));
    if query != Some("thumb") {
        return Some(Some(std::fs::read(copy).ok()?));
    }
    let _slot = SHRINKING.take();
    Some(thumb(&copy).ok())
}

/// The three parts of an address: whose picture, its kind and which one.
pub fn parts_of(uri: &Uri) -> Option<(Uuid, &str, &str)> {
    let mut path = uri.path().strip_prefix('/')?.split('/');
    let (id, kind, which) = (path.next()?, path.next()?, path.next()?);
    match path.next() {
        Some(_) => None,
        None => Some((id.parse().ok()?, kind, which)),
    }
}

/// Answers with what `picture` finds for the account that is open.
pub fn answer(
    scope: &dyn Fn() -> Scope,
    picture: impl FnOnce(Scope) -> Found,
) -> Response<Vec<u8>> {
    let asked_by = scope();
    let found = picture(asked_by);
    // Another account may have been opened while it was drawn.
    let found = found.filter(|_| scope() == asked_by);
    let mut answer = match found {
        None => failure(StatusCode::NOT_FOUND, "not found"),
        Some(None) => failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the page cannot be drawn",
        ),
        Some(Some(jpeg)) => response(StatusCode::OK, "image/jpeg", jpeg),
    };
    // Kept here, where it is known whose it is.
    let headers = answer.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    answer
}

fn width_of(query: &str) -> u32 {
    let given = query.split('&').find_map(|one| one.strip_prefix("w="));
    let width = given.and_then(|w| w.parse().ok()).unwrap_or(USUAL_WIDTH);
    width.clamp(WIDTHS.0, WIDTHS.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_is_kept_within_bounds() {
        assert_eq!(width_of("w=9999&k=1"), 3000);
        assert_eq!(width_of("w=7"), 200);
        assert_eq!(width_of("k=1&w=wide"), USUAL_WIDTH);
    }

    #[test]
    fn only_the_latest_pictures_are_kept() {
        let pages = Pages::default();
        let key = |n: u32| (Uuid::nil(), "k".to_owned(), n);
        for n in 0..MOST_KEPT as u32 {
            pages.put(key(n), vec![1]);
        }
        assert!(pages.get(&key(0)).is_some());
        pages.put(key(1000), vec![1]);
        // The first was looked at since, so the second went.
        assert!(pages.get(&key(0)).is_some() && pages.get(&key(1)).is_none());
        assert_eq!(pages.0.lock().unwrap().len(), MOST_KEPT);
    }
}
