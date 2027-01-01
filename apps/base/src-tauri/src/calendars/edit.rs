//! What the user changes in a finished calendar, and the photos there are for that.

use std::collections::BTreeSet;

use core_app::App;
use core_book::calendar::{
    CalendarEdit, CalendarEditError, CalendarState, FoundPhoto, NewPhoto, Page, shown_as_out,
};
use core_book::when::LocalTime;
use core_book::{BookError, Done, StoreError};
use core_storage::Scope;
use jiff::tz::TimeZone;
use serde::Serialize;
use uuid::Uuid;

use super::forms::OpenCalendar;
use super::{Calendars, TOO_LONG, cover_text, failed, pages};
use crate::error::{CommandError, CommandResult};
use crate::library::pick::OfMonth;
use crate::library::{self, Hit, Photos};
use crate::making::{FreeSpace, busy};
use crate::media;

/// What can be put on a page, for the page of Base to choose from.
#[derive(Serialize)]
pub struct Candidates {
    /// Of the photos the calendar has: those kept for this month or standing on this
    /// sheet; for the cover all. By date; those without one at the end.
    pub(super) kept: Vec<Candidate>,
    /// The other photos of the month, of the period and the tours and folders the
    /// calendar was made of. By date. None for the cover.
    pub(super) month: Vec<Candidate>,
    /// Those of the folders that are not connected; their photos are missing.
    pub(super) away: Vec<Uuid>,
    /// A code if the photos of the month cannot be read; `kept` is right all the same.
    pub(super) unread: Option<&'static str>,
}

#[derive(Serialize)]
pub(super) struct Candidate {
    pub(super) photo: Uuid,
    pub(super) taken: Option<LocalTime>,
    /// Where it stands in the calendar: putting it elsewhere exchanges the two.
    pub(super) at: Option<Place>,
    pub(super) picture: Picture,
}

#[derive(Serialize)]
pub(super) struct Place {
    pub(super) page: Page,
    pub(super) field: usize,
}

/// The address of a small picture.
#[derive(Serialize)]
pub(super) struct Picture {
    pub(super) scheme: &'static str,
    pub(super) path: String,
}

impl Calendars {
    /// A calendar of the open account that can be changed now.
    pub(super) fn changeable(&self, scope: Scope, id: Uuid) -> CommandResult<CalendarState> {
        let state = self.state(scope, id)?;
        // It is there a moment before its run is over, which looks for changes.
        match self.making.is_making(id) {
            true => Err(busy()),
            false => Ok(state),
        }
    }

    /// Reads in the photo an edit puts into the calendar, if it is a new one. Nobody
    /// has to wait for that, so the account may change meanwhile.
    pub(super) fn new_photo(
        &self,
        scope: Scope,
        id: Uuid,
        edit: &CalendarEdit,
        find: impl FnOnce(Uuid) -> CommandResult<Option<FoundPhoto>>,
    ) -> CommandResult<Option<NewPhoto>> {
        self.changeable(scope, id)?;
        let Some((photo, ..)) = edit.brings() else {
            return Ok(None);
        };
        let calendar = self.store.calendar(id).map_err(failed)?;
        if calendar.photos.contains_key(&photo) {
            return Ok(None);
        }
        let found = find(photo)?.ok_or_else(photo_gone)?;
        match self.store.new_photo(id, &found) {
            Ok(new) => Ok(Some(new)),
            Err(StoreError::Book(_)) if !found.file.is_file() => Err(photo_gone()),
            Err(StoreError::Book(BookError::Picture(_))) => Err(CommandError::new(
                "calendar_photo",
                "the photo cannot be read",
            )),
            // Of the disk, and may say where.
            Err(StoreError::Book(_)) => Err(CommandError::new("io", "the photo cannot be copied")),
            Err(error) => Err(failed(error)),
        }
    }

    /// If it fails, nothing changed, but for `io`, as with a book.
    pub(super) fn edit(
        &self,
        scope: Scope,
        id: Uuid,
        edit: CalendarEdit,
        new: Option<NewPhoto>,
    ) -> CommandResult<OpenCalendar> {
        self.changeable(scope, id)?;
        self.store.edit(id, edit, new).map_err(failed)?;
        self.open(scope, id)
    }

    /// Takes back the last change; if there is none, the calendar stays as it is.
    pub(super) fn undo(&self, scope: Scope, id: Uuid) -> CommandResult<OpenCalendar> {
        self.changeable(scope, id)?;
        self.store.undo(id).map_err(failed)?;
        self.open(scope, id)
    }

    /// Makes a second one with this title and gives that back.
    pub(super) fn copy(
        &self,
        scope: Scope,
        id: Uuid,
        title: &str,
        free_space: FreeSpace,
    ) -> CommandResult<OpenCalendar> {
        let title = cover_text(title, TOO_LONG)?;
        self.changeable(scope, id)?;
        // If nobody knows, the disk will say so.
        let has_room = |bytes| free_space(&self.data_dir).map_or(true, |free| free > bytes);
        let copy = self.store.copy(id, title, &has_room).map_err(failed)?;
        self.open(scope, copy)
    }

    /// For a sheet, or for the cover. `scope` is asked again at the end: another account
    /// may be open by then.
    pub(super) fn candidates(
        &self,
        (app, photos, zone): (&App, &Photos, &TimeZone),
        scope: &dyn Fn() -> Scope,
        id: Uuid,
        sheet: Option<usize>,
    ) -> CommandResult<Candidates> {
        let state = self.state(scope(), id)?;
        let calendar = self.store.calendar(id).map_err(failed)?;
        let page = sheet.map_or(Page::Cover, Page::Month);
        if !calendar.pages().any(|known| known == page) {
            return Err(failed(CalendarEditError::NotHere.into()));
        }
        let candidate = |photo, taken, picture| {
            let at = calendar.place_of(photo);
            Candidate {
                photo,
                taken,
                at: at.map(|(page, field)| Place { page, field }),
                picture,
            }
        };
        let copy = |photo| Picture {
            scheme: pages::SCHEME,
            path: format!("{id}/photo/{photo}?thumb"),
        };
        let is_kept = |photo: &Uuid| {
            let known = calendar.photos.get(photo);
            known.is_some_and(|known| {
                let is_for = |sheet| known.months.contains(&sheet);
                let stands = |(on, _)| on == page;
                sheet.is_none_or(is_for) || calendar.place_of(*photo).is_some_and(stands)
            })
        };
        // What is none for a calendar is not offered again, unless it is on a page. The
        // calendar may be older than the question, and the words younger than it.
        let known: BTreeSet<Uuid> = calendar.photos.keys().copied().collect();
        let done = self.store.done(id).map_err(CommandError::from);
        let out = photos.out_of(app, state.owner, &known, zone);
        let (done, out, unsure) = match (done, out) {
            (Ok(done), Ok(mut out)) => {
                out.extend(known.iter().filter(|photo| done.is_out(**photo)));
                (done, out, None)
            }
            // Nobody can tell which are none for it, so none is offered.
            (Err(error), _) | (_, Err(error)) => (
                Done::default(),
                known.iter().copied().collect(),
                Some(error.code),
            ),
        };
        let is_offered = |photo: &Uuid| !out.contains(photo) || calendar.place_of(*photo).is_some();
        let kept = calendar
            .photos
            .iter()
            .filter(|(photo, _)| is_kept(photo) && is_offered(photo));
        let kept = kept.map(|(photo, known)| candidate(*photo, known.taken, copy(*photo)));
        let mut kept: Vec<Candidate> = kept.collect();
        kept.sort_by_key(|one| (one.taken.is_none(), one.taken.map(|taken| taken.0)));

        let of_month = sheet.filter(|_| unsure.is_none()).map(|sheet| {
            let of = (state.owner, &state.asked.sources, &state.asked.period);
            let month = calendar.month(sheet).1;
            // With those it was made without, to know them again.
            let without = done.marks.keys().filter(|photo| done.is_out(**photo));
            let known = known.iter().chain(without).copied().collect();
            photos.of_month(app, of, &known, month, zone, state.counted_from_ms())
        });
        let of_month = of_month.unwrap_or_else(|| Ok(OfMonth::default()));
        self.state(scope(), id)?;
        let (of_month, unread) = match of_month {
            Ok(of_month) => (of_month, unsure),
            Err(error) => (OfMonth::default(), Some(error.code)),
        };
        let taken: Vec<_> = of_month
            .photos
            .iter()
            .map(|(hit, at)| (hit.id, *at))
            .collect();
        let without = shown_as_out(&done, &taken);
        let others = of_month.photos.into_iter();
        let others = others
            .filter(|(Hit { id, .. }, _)| !is_kept(id) && is_offered(id) && !without.contains(id));
        let month = others.map(|(Hit { id, tour }, taken)| {
            let picture = match calendar.photos.contains_key(&id) {
                true => copy(id),
                false => Picture {
                    scheme: if tour {
                        media::SCHEME
                    } else {
                        library::media::SCHEME
                    },
                    path: format!("{id}?thumb"),
                },
            };
            candidate(id, Some(taken), picture)
        });
        Ok(Candidates {
            kept,
            month: month.collect(),
            away: of_month.away,
            unread,
        })
    }
}

fn photo_gone() -> CommandError {
    CommandError::new("calendar_photo_gone", "the photo is not there")
}

/// With the texts as they are stored.
pub(super) fn checked(edit: CalendarEdit) -> CommandResult<CalendarEdit> {
    Ok(match edit {
        CalendarEdit::Title(text) => CalendarEdit::Title(cover_text(&text, TOO_LONG)?),
        CalendarEdit::Below(text) => CalendarEdit::Below(cover_text(&text, TOO_LONG)?),
        edit => edit,
    })
}
