//! Changing a calendar, and taking that back, see [`crate::steps`].

use std::io;

use uuid::Uuid;

use super::{CALENDAR, Calendars, NewPhoto, PROPOSAL};
use crate::calendar::choice::Photos;
use crate::calendar::{
    CALENDAR_VERSION, Calendar, CalendarEdit, CalendarEditError, apply_calendar,
};
use crate::folders::alone;
use crate::steps::{Stepped, Steps};
use crate::store::StoreError;

impl Stepped for Calendar {
    type Edit = CalendarEdit;
    const NOW: &'static str = CALENDAR;
    const PROPOSAL: &'static str = PROPOSAL;
    const VERSION: u32 = CALENDAR_VERSION;

    fn photos(&self) -> &Photos {
        &self.photos
    }

    fn photos_mut(&mut self) -> &mut Photos {
        &mut self.photos
    }

    fn exchanged(&self, edit: &CalendarEdit) -> Option<(Uuid, Option<Uuid>)> {
        let (with, page, field) = edit.brings()?;
        Some((with, self.on_page(page).into_iter().nth(field).flatten()))
    }

    fn bringing(edit: CalendarEdit, photo: Uuid) -> CalendarEdit {
        edit.bringing(photo)
    }

    fn without_proposal(edit: &CalendarEdit) -> Option<StoreError> {
        let is_back = matches!(edit, CalendarEdit::AsProposed { .. });
        is_back.then(|| CalendarEditError::NoProposal.into())
    }
}

impl Calendars {
    fn stepped(&self, id: Uuid) -> Steps<'_, Calendar> {
        Steps::of(&self.folders, id)
    }

    /// Reads, changes and stores in one go, and keeps the calendar as it was, see
    /// [`Calendars::undo`]; changes of one calendar wait for each other. If `change`
    /// fails or changes nothing, nothing is stored. It must not write to the same
    /// calendar through a [`Calendars`], nor look at it in the list: that would wait
    /// for ever.
    pub fn change<T>(
        &self,
        id: Uuid,
        change: impl FnOnce(&mut Calendar) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        alone(id, || {
            self.state(id)?;
            let before = self.calendar(id)?;
            let mut calendar = before.clone();
            let result = change(&mut calendar)?;
            self.stepped(id).store(&before, &calendar, None)?;
            Ok(result)
        })
    }

    /// Changes a calendar as the user wants it, with the photo that comes into it for
    /// that, and gives it back. If the calendar has that photo already, under whatever
    /// id, it is that one which changes places. As [`Calendars::change`].
    pub fn edit(
        &self,
        id: Uuid,
        edit: CalendarEdit,
        new: Option<NewPhoto>,
    ) -> Result<Calendar, StoreError> {
        alone(id, || {
            self.state(id)?;
            let (steps, before) = (self.stepped(id), self.calendar(id)?);
            let (calendar, new) =
                steps.edited(&before, edit, new.as_ref(), |calendar, proposed, edit| {
                    Ok(apply_calendar(calendar, proposed, edit)?)
                })?;
            steps.store(&before, &calendar, new)?;
            Ok(calendar)
        })
    }

    /// Takes back the last change that is kept, of any kind, and gives the calendar
    /// back; `None` if there is none.
    pub fn undo(&self, id: Uuid) -> Result<Option<Calendar>, StoreError> {
        alone(id, || {
            self.state(id)?;
            self.stepped(id).undo()
        })
    }

    /// Whether there is a change to be taken back from `now`, the calendar as it is.
    pub fn can_undo(&self, id: Uuid, now: &Calendar) -> bool {
        self.stepped(id).can_undo(now)
    }

    /// The numbers of the steps, the oldest first.
    pub(super) fn steps(&self, id: Uuid) -> io::Result<Vec<u64>> {
        self.stepped(id).numbers()
    }
}
