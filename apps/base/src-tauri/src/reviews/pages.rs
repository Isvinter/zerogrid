//! The `review` scheme: the pages of reviews as pictures. Only the open account gets them.
//!
//! `review://localhost/<review>/page/<n>?k=<key>&w=<width>`: the n-th of its pages, 0 is
//! the cover. The key makes the address another one when the page changes.

use core_book::review::{review_page, review_page_key};
use core_storage::Scope;
use tauri::http::{Request, Response, Uri};
use tauri::{AppHandle, Manager};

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
    let (id, "page", which) = parts_of(uri)? else {
        return None;
    };
    let review = reviews.review(scope, id).ok()?;
    let page = *review.pages().get(which.parse::<usize>().ok()?)?;
    let folder = reviews.store.folder(id);
    let key = review_page_key(&review, page);
    Some(reviews.pages.page(id, key, uri.query(), |width| {
        review_page(&review, &folder, page, width as f32 / PAGE_INCHES)
    }))
}
