//! Puts a page back to what was made.

use uuid::Uuid;

use super::choice::exchanged;
use super::{CalendarEditError, field_of};
use crate::calendar::{Calendar, Page};

/// Whether nothing of a page is another one than was made, but for the title.
pub fn is_as_proposed(calendar: &Calendar, proposed: &Calendar, page: Page) -> bool {
    let photos = calendar.on_page(page);
    let crop = |of: &Calendar, id: &Uuid| of.photos.get(id).and_then(|photo| photo.crop);
    let same_crop = |id: &Uuid| crop(calendar, id) == crop(proposed, id);
    let looks = |of: &Calendar| match page {
        Page::Cover => Some((None, of.cover.colour)),
        Page::Month(sheet) => {
            let sheet = of.sheets.get(sheet)?;
            Some((Some(sheet.cut), sheet.colour))
        }
    };
    looks(calendar) == looks(proposed)
        && photos == proposed.on_page(page)
        && photos.iter().flatten().all(same_crop)
}

/// The photos of the page that stand elsewhere by now change places with those that
/// came for them.
pub(super) fn put_back(
    calendar: &mut Calendar,
    proposed: &Calendar,
    page: Page,
) -> Result<(), CalendarEditError> {
    let wanted = proposed.on_page(page);
    if wanted.is_empty() || calendar.on_page(page).is_empty() {
        return Err(CalendarEditError::NotHere);
    }
    if is_as_proposed(calendar, proposed, page) {
        return Ok(());
    }
    let moved = exchanged(
        page,
        &calendar.on_page(page),
        &wanted,
        |photo| calendar.place_of(photo),
        |photo, to| proposed.on_page(to).contains(&Some(photo)),
    );
    for ((to, at), photo) in &moved {
        if photo.is_some() {
            *field_of(calendar, *to, *at)? = *photo;
        }
    }

    for photo in wanted.iter().flatten() {
        let first = proposed.photos.get(photo);
        let first = first.ok_or(CalendarEditError::NotHere)?;
        let known = calendar.photos.entry(*photo);
        known.or_insert_with(|| first.clone()).crop = first.crop;
    }
    match page {
        Page::Cover => {
            calendar.cover = proposed.cover.clone();
        }
        Page::Month(sheet) => {
            let first = proposed.sheets.get(sheet);
            calendar.sheets[sheet] = first.ok_or(CalendarEditError::NotHere)?.clone();
        }
    }
    // Nothing is left to go there: then what was there at first, if it is free.
    for ((to, at), _) in moved.into_iter().filter(|(_, photo)| photo.is_none()) {
        let first = proposed.on_page(to).into_iter().flatten();
        let mut free = first.filter(|photo| calendar.place_of(*photo).is_none());
        let free = free.find(|photo| calendar.photos.contains_key(photo));
        *field_of(calendar, to, at)? = free;
    }
    Ok(())
}
