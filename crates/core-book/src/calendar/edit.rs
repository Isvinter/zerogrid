//! What the user can change in a finished calendar. How each change is taken back
//! is the business of the store, which keeps the calendar as it was before.

mod back;
pub(crate) mod choice;
mod sheets;

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use self::back::is_as_proposed;

use self::choice::drop_lightest;
use self::sheets::{best_spare, next_cut, set_anew, tell_months};
use super::colour::choose_colours_of;
use super::{Calendar, Cut, MonthSheet, Page, colours_of};
use crate::picture::Crop;

/// The most photos on a sheet.
const MOST: usize = 4;

/// Sheets and fields count from 0. A photo that is to come in from elsewhere has to
/// be known to the calendar before, see [`NewPhoto`](super::NewPhoto). `seen` is what the
/// user saw in that field, `None` if it was empty: if something else is there by now,
/// they meant another one.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarEdit {
    /// Whoever takes it from the user looks at its length.
    Title(String),
    /// The line below the title; as that.
    Below(String),
    /// As `Photo`, for the cover.
    CoverPhoto { with: Uuid, seen: Option<Uuid> },
    /// Two that are both in the calendar change places, also with an empty field.
    Photo {
        sheet: usize,
        field: usize,
        with: Uuid,
        seen: Option<Uuid>,
    },
    /// The sheet has one field less then; the last one stays, but empty.
    LeaveOut {
        sheet: usize,
        field: usize,
        seen: Option<Uuid>,
    },
    /// `None`: the one that is reckoned. It holds for the photo wherever it is.
    Crop { photo: Uuid, crop: Option<Crop> },
    /// Empty fields are filled from the photos kept for this month that stand
    /// nowhere; where there are none, they stay empty. Of too many photos those that
    /// matter least go.
    Count { sheet: usize, count: usize },
    /// The next cut for as many photos; the first again after the last.
    NextCut { sheet: usize },
    /// The next of [`colours_of`]; the first again after the last.
    NextColour { page: Page },
    /// Photos, cut, colour and crops as they were made; not the title. Its photos
    /// that stand elsewhere by now change places.
    AsProposed { page: Page },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CalendarEditError {
    #[error("this is not at that place in the calendar")]
    NotHere,
    #[error("another photo is there by now")]
    Changed,
    #[error("there is no other one to choose")]
    NoOther,
    #[error("this is no part of a photo")]
    Crop,
    #[error("it is not known any more how the calendar was made")]
    NoProposal,
}

/// Without the texts, which are private.
impl fmt::Debug for CalendarEdit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            CalendarEdit::Title(_) => "Title",
            CalendarEdit::Below(_) => "Below",
            CalendarEdit::CoverPhoto { .. } => "CoverPhoto",
            CalendarEdit::Photo { .. } => "Photo",
            CalendarEdit::LeaveOut { .. } => "LeaveOut",
            CalendarEdit::Crop { .. } => "Crop",
            CalendarEdit::Count { .. } => "Count",
            CalendarEdit::NextCut { .. } => "NextCut",
            CalendarEdit::NextColour { .. } => "NextColour",
            CalendarEdit::AsProposed { .. } => "AsProposed",
        })
    }
}

impl CalendarEdit {
    /// The photo it puts somewhere, and where.
    pub fn brings(&self) -> Option<(Uuid, Page, usize)> {
        match *self {
            CalendarEdit::CoverPhoto { with, .. } => Some((with, Page::Cover, 0)),
            CalendarEdit::Photo {
                sheet, field, with, ..
            } => Some((with, Page::Month(sheet), field)),
            _ => None,
        }
    }

    /// The same with the photo it puts somewhere under the id the calendar knows it by.
    pub(super) fn bringing(mut self, known: Uuid) -> CalendarEdit {
        if let CalendarEdit::CoverPhoto { with, .. } | CalendarEdit::Photo { with, .. } = &mut self
        {
            *with = known;
        }
        self
    }
}

/// Changes a calendar; if that fails, nothing of it. `proposed` is the calendar as it
/// was made.
///
/// Where the photos of a sheet change, cut and colour are chosen again, unless the user
/// chose them; a cut of theirs goes only when the number of photos changes, and until
/// then each photo stands in the very field it was put in. The other pages stay as they
/// are.
pub fn apply_calendar(
    calendar: &mut Calendar,
    proposed: &Calendar,
    edit: CalendarEdit,
) -> Result<(), CalendarEditError> {
    let mut new = calendar.clone();
    change(&mut new, proposed, edit)?;
    let mut recoloured = Vec::new();
    for page in calendar.pages() {
        let (before, now) = (calendar.on_page(page), new.on_page(page));
        if before == now {
            continue;
        }
        let sorted = |mut photos: Vec<Option<Uuid>>| {
            photos.sort_unstable();
            photos
        };
        // A page that is as it was made has the cut and the colour of then.
        let is_other = sorted(before) != sorted(now) && !is_as_proposed(&new, proposed, page);
        let picked = match page {
            Page::Cover => new.cover.picked,
            Page::Month(sheet) => {
                if is_other && !new.sheets[sheet].cut_picked {
                    set_anew(&mut new, sheet);
                }
                tell_months(&mut new, sheet);
                new.sheets[sheet].picked
            }
        };
        if is_other && !picked {
            recoloured.push(page);
        }
    }
    if !recoloured.is_empty() {
        choose_colours_of(&mut new, &recoloured);
    }
    if new != *calendar {
        forget_unwanted(&mut new, proposed);
        *calendar = new;
    }
    Ok(())
}

/// Does the change but for what is chosen anew after it.
fn change(
    calendar: &mut Calendar,
    proposed: &Calendar,
    edit: CalendarEdit,
) -> Result<(), CalendarEditError> {
    use CalendarEditError::{Changed, NoOther, NotHere};
    match edit {
        CalendarEdit::Title(text) => calendar.title = text,
        CalendarEdit::Below(text) => calendar.below = text,
        CalendarEdit::CoverPhoto { with, seen } => put(calendar, Page::Cover, 0, with, seen)?,
        CalendarEdit::Photo {
            sheet,
            field,
            with,
            seen,
        } => put(calendar, Page::Month(sheet), field, with, seen)?,
        CalendarEdit::LeaveOut { sheet, field, seen } => {
            let on = sheet_of(calendar, sheet)?;
            if on.photos.get(field) != Some(&seen) {
                return Err(Changed);
            }
            match on.photos.len() {
                1 => on.photos[0] = None,
                _ => drop(on.photos.remove(field)),
            }
            any_cut(on);
        }
        CalendarEdit::Crop { photo, crop } => {
            let is_part = |crop: &Crop| [crop.x, crop.y].iter().all(|v| (0.0..=1.0).contains(v));
            if !crop.as_ref().is_none_or(is_part) {
                return Err(CalendarEditError::Crop);
            }
            calendar.place_of(photo).ok_or(Changed)?;
            calendar.photos.get_mut(&photo).ok_or(Changed)?.crop = crop;
        }
        CalendarEdit::Count { sheet, count } => {
            sheet_of(calendar, sheet)?;
            if !(1..=MOST).contains(&count) {
                return Err(NotHere);
            }
            drop_lightest(&calendar.photos, &mut calendar.sheets[sheet].photos, count);
            calendar.sheets[sheet].photos.resize(count, None);
            any_cut(&mut calendar.sheets[sheet]);
            for field in 0..count {
                if calendar.sheets[sheet].photos[field].is_none() {
                    calendar.sheets[sheet].photos[field] = best_spare(calendar, sheet);
                }
            }
        }
        CalendarEdit::NextCut { sheet } => {
            sheet_of(calendar, sheet)?;
            if !next_cut(calendar, sheet) {
                return Err(NoOther);
            }
            calendar.sheets[sheet].cut_picked = true;
        }
        CalendarEdit::NextColour { page } => {
            let all = colours_of(calendar, page);
            let (colour, picked) = match page {
                Page::Cover => (&mut calendar.cover.colour, &mut calendar.cover.picked),
                Page::Month(sheet) => {
                    let sheet = calendar.sheets.get_mut(sheet).ok_or(NotHere)?;
                    (&mut sheet.colour, &mut sheet.picked)
                }
            };
            let at = all.iter().position(|one| one == colour);
            let next = all[at.map_or(0, |at| (at + 1) % all.len())];
            if next == *colour {
                return Err(NoOther);
            }
            (*colour, *picked) = (next, true);
        }
        CalendarEdit::AsProposed { page } => back::put_back(calendar, proposed, page)?,
    }
    Ok(())
}

/// A sheet with an entry for each of its fields.
fn sheet_of(calendar: &mut Calendar, sheet: usize) -> Result<&mut MonthSheet, CalendarEditError> {
    let sheet = calendar.sheets.get_mut(sheet);
    let sheet = sheet.ok_or(CalendarEditError::NotHere)?;
    sheet.photos.resize(sheet.cut.count(), None);
    Ok(sheet)
}

/// Gives a sheet with more or less photos than before a cut for as many, until the
/// right one is chosen.
fn any_cut(sheet: &mut MonthSheet) {
    if let [first, ..] = Cut::of(sheet.photos.len())
        && sheet.cut.count() != sheet.photos.len()
    {
        (sheet.cut, sheet.cut_picked) = (*first, false);
    }
}

/// What a field has, to be changed.
fn field_of(
    calendar: &mut Calendar,
    page: Page,
    field: usize,
) -> Result<&mut Option<Uuid>, CalendarEditError> {
    let of_page = match page {
        Page::Cover => (field == 0).then_some(&mut calendar.cover.photo),
        Page::Month(sheet) => sheet_of(calendar, sheet)?.photos.get_mut(field),
    };
    // The sheet had more photos before.
    of_page.ok_or(CalendarEditError::Changed)
}

/// Puts `with` into a field, and what was there where `with` was, if that was
/// anywhere.
fn put(
    calendar: &mut Calendar,
    page: Page,
    field: usize,
    with: Uuid,
    seen: Option<Uuid>,
) -> Result<(), CalendarEditError> {
    if !calendar.photos.contains_key(&with) {
        return Err(CalendarEditError::NotHere);
    }
    let from = calendar.place_of(with);
    let there = field_of(calendar, page, field)?;
    if *there != seen {
        return Err(CalendarEditError::Changed);
    }
    let gone = there.replace(with);
    if let Some((page, field)) = from {
        // Last, for it may be the same field.
        *field_of(calendar, page, field)? = gone;
    }
    Ok(())
}

/// Forgets the photos that stand nowhere, are kept for no month and were not there
/// at first: the user found them, and can find them again.
fn forget_unwanted(calendar: &mut Calendar, proposed: &Calendar) {
    let pages: Vec<Page> = calendar.pages().collect();
    let on_pages = pages.into_iter().flat_map(|page| calendar.on_page(page));
    let on_pages: BTreeSet<Uuid> = on_pages.flatten().collect();
    calendar.photos.retain(|id, photo| {
        on_pages.contains(id) || !photo.months.is_empty() || proposed.photos.contains_key(id)
    });
}

#[cfg(test)]
pub(super) mod tests;
