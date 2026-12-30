//! The `calendar` scheme: the pages of calendars and their photos, as pictures. Only
//! the open account gets them.
//!
//! `calendar://localhost/<calendar>/page/<n>?k=<key>&w=<width>`: 0 is the cover, 1 to
//! 12 are the sheets. The key makes the address another one when the page changes.
//! `calendar://localhost/<calendar>/photo/<photo>[?thumb]`: the copy in the calendar.

use core_book::calendar::{Page, calendar_page, page_key};
use core_storage::Scope;
use tauri::http::{Request, Response, Uri};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::Calendars;
use crate::account::Accounts;
use crate::page_pictures::{self, Found, parts_of};

pub const SCHEME: &str = "calendar";
const PAGE_INCHES: f32 = 297.0 / 25.4;

/// Answers one request to the scheme. Blocking: reads files and draws.
pub fn respond(handle: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let accounts = handle.state::<Accounts>();
    let calendars = handle.state::<Calendars>();
    answer(&calendars, &|| accounts.scope(), request.uri())
}

pub(super) fn answer(
    calendars: &Calendars,
    scope: &dyn Fn() -> Scope,
    uri: &Uri,
) -> Response<Vec<u8>> {
    page_pictures::answer(scope, |asked_by| picture(calendars, asked_by, uri))
}

fn picture(calendars: &Calendars, scope: Scope, uri: &Uri) -> Found {
    let (id, kind, which) = parts_of(uri)?;
    let calendar = calendars.calendar(scope, id).ok()?;
    let folder = calendars.store.folder(id);
    match kind {
        "page" => {
            let page: Page = calendar.pages().nth(which.parse().ok()?)?;
            let key = page_key(&calendar, page);
            Some(calendars.pages.page(id, key, uri.query(), |width| {
                calendar_page(&calendar, &folder, page, width as f32 / PAGE_INCHES)
            }))
        }
        "photo" => {
            let photo: Uuid = which.parse().ok()?;
            calendar.photos.get(&photo)?;
            page_pictures::photo(&folder, photo, uri.query())
        }
        _ => None,
    }
}
