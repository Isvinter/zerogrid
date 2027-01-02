//! The `review` scheme: the pages of reviews as pictures. Only the open account gets them.
//!
//! `review://localhost/<review>/page/<n>?k=<key>&w=<width>`: the n-th of its pages, 0 is
//! the cover. The key makes the address another one when the page changes, and tells which
//! page is meant where others came and went since.
//! `review://localhost/<review>/photo/<photo>`: a photo that it has, with `?thumb` small.

use core_book::review::{Review, ReviewPage, review_page, review_page_key};
use core_storage::Scope;
use tauri::http::{Request, Response, Uri};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::Reviews;
use crate::account::Accounts;
use crate::page_pictures::{self, Found, parts_of};

pub const SCHEME: &str = "review";
const PAGE_INCHES: f32 = 297.0 / 25.4;

/// Answers one request to the scheme. Blocking: reads files and draws.
pub fn respond(handle: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let accounts = handle.state::<Accounts>();
    let reviews = handle.state::<Reviews>();
    answer(&reviews, &|| accounts.scope(), request.uri())
}

pub(super) fn answer(reviews: &Reviews, scope: &dyn Fn() -> Scope, uri: &Uri) -> Response<Vec<u8>> {
    page_pictures::answer(scope, |asked_by| picture(reviews, asked_by, uri))
}

fn picture(reviews: &Reviews, scope: Scope, uri: &Uri) -> Found {
    let (id, kind, which) = parts_of(uri)?;
    let review = reviews.review(scope, id).ok()?;
    let folder = reviews.store.folder(id);
    match kind {
        "page" => {
            let (page, key) = page_at(&review, which.parse().ok()?, key_of(uri))?;
            Some(reviews.pages.page(id, key, uri.query(), |width| {
                review_page(&review, &folder, page, width as f32 / PAGE_INCHES)
            }))
        }
        "photo" => {
            let photo: Uuid = which.parse().ok()?;
            review.photos.get(&photo)?;
            page_pictures::photo(&folder, photo, uri.query())
        }
        _ => None,
    }
}

fn key_of(uri: &Uri) -> Option<&str> {
    let mut query = uri.query()?.split('&');
    query.find_map(|one| one.strip_prefix("k="))
}

/// The page that was at this place when it looked as `key` says, with its key of now. It may
/// be elsewhere since; if no page looks like that any more there is none, as another page
/// must not be taken for it. The cover is always the cover.
fn page_at(review: &Review, at: usize, key: Option<&str>) -> Option<(ReviewPage, String)> {
    let pages = review.pages();
    let with_key = |page: &ReviewPage| (*page, review_page_key(review, *page));
    let there = pages.get(at).map(with_key);
    let is_it = |(page, now): &(ReviewPage, String)| {
        *page == ReviewPage::Cover || key.is_none_or(|key| key == now)
    };
    let elsewhere = || {
        let mut pages = pages.iter().map(with_key);
        pages.find(|(_, now)| key == Some(now))
    };
    there.filter(is_it).or_else(elsewhere)
}
