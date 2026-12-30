//! Puts a page back to what was made.

use uuid::Uuid;

use super::{CalendarEditError, field_of};
use crate::calendar::{Calendar, Page};

/// Whether a photo that leaves, with its field, goes to the page of one that comes,
/// with the field for that.
type Rule<'a> = &'a dyn Fn((usize, Uuid), (usize, Page)) -> bool;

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
    // What stands here and has to go, with its field.
    let mut leaving: Vec<(usize, Uuid)> = Vec::new();
    for (field, photo) in calendar.on_page(page).into_iter().enumerate() {
        let photo = photo.filter(|photo| !wanted.contains(&Some(*photo)));
        leaving.extend(photo.map(|photo| (field, photo)));
    }
    // What is to stand here and stands on another page: its field here, and there.
    let mut coming: Vec<(usize, (Page, usize))> = Vec::new();
    for (field, photo) in wanted.iter().enumerate() {
        let from = photo.and_then(|photo| calendar.place_of(photo));
        coming.extend(from.filter(|(on, _)| *on != page).map(|from| (field, from)));
    }
    // Best a photo goes home, then to where the one of its field was.
    let goes_home = |photo: Uuid, to: Page| proposed.on_page(to).contains(&Some(photo));
    let rules: [Rule; 3] = [
        &|(_, photo), (_, to)| goes_home(photo, to),
        &|(field, _), (other, _)| field == other,
        &|_, _| true,
    ];
    for fits in rules {
        let mut left = Vec::new();
        for (field, (to, at)) in coming {
            match leaving.iter().position(|out| fits(*out, (field, to))) {
                Some(out) => *field_of(calendar, to, at)? = Some(leaving.remove(out).1),
                None => left.push((field, (to, at))),
            }
        }
        coming = left;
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
    for (_, (to, at)) in coming {
        let first = proposed.on_page(to).into_iter().flatten();
        let mut free = first.filter(|photo| calendar.place_of(*photo).is_none());
        let free = free.find(|photo| calendar.photos.contains_key(photo));
        *field_of(calendar, to, at)? = free;
    }
    Ok(())
}
