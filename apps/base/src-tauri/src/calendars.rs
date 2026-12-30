//! Photo calendars and the list of birthdays they show. Both belong to the
//! account they were made in and go with it, see [`accounts`].
//!
//! A calendar is made in the background, see [`job`], and nothing else is made
//! meanwhile, see [`Making`]. Whatever is asked for is only given to its account.

mod accounts;
mod check;
pub mod commands;
mod edit;
mod forms;
mod job;
pub mod pages;
mod pdf;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use core_book::calendar::{
    Asked, COVER_CHARS, Calendar, CalendarState, Calendars as Store, Holidays, Preset,
};
use core_book::{PHOTOS, Progress, StoreError};
use core_storage::Scope;
use serde::Serialize;
use uuid::Uuid;

use self::check::LastModels;
use self::forms::{CalendarsOverview, OpenCalendar, PresetView, RunningCalendar};
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::library::notes::Notes;
use crate::making::{Making, Step, What, busy};
use crate::page_pictures::Pages;

const PENDING: &str = "calendars-pending.json";
/// In bytes: what the copies of a calendar can take until those it does not need are
/// removed.
const ROOM: u64 = 1_500_000_000;

/// Managed state: the stored calendars, and the one that is being made.
pub struct Calendars {
    store: Store,
    notes: Notes,
    data_dir: PathBuf,
    /// The place it shares with the books.
    making: Arc<Making>,
    pages: Pages,
    models: LastModels,
}

/// A calendar that counts as being made until [`Calendars::end`].
#[derive(Debug)]
pub struct Started {
    pub calendar: Uuid,
    pub owner: Option<Uuid>,
    pub stop: Arc<AtomicBool>,
}

/// What goes with an account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    pub calendars: usize,
    /// Birthdays and other days of the list.
    pub own_days: usize,
    /// Whether that list cannot be read, so that nobody knows how many there are.
    pub days_unread: bool,
}

impl Count {
    pub fn is_nothing(self) -> bool {
        self == Count::default()
    }
}

/// How many bytes are free at a place.
type FreeSpace<'a> = &'a dyn Fn(&Path) -> io::Result<u64>;

fn not_found() -> CommandError {
    CommandError::new("not_found", "there is no such calendar")
}

/// With codes and words for a calendar, which name nothing of it.
fn failed(error: StoreError) -> CommandError {
    let (code, message) = match error {
        StoreError::Gone => return not_found(),
        StoreError::Damaged => ("calendar_damaged", "the calendar is damaged"),
        StoreError::Newer => ("calendar_newer", "the calendar is of a newer version"),
        StoreError::Finished => ("calendar_finished", "the calendar is finished"),
        StoreError::Book(_) => return pages_failed(),
        // Those of the list of days have codes of their own.
        error => return error.into(),
    };
    CommandError::new(code, message)
}

/// Without why: that would name the page and what is on it.
fn pages_failed() -> CommandError {
    CommandError::new("calendar_pages", "the pages cannot be made")
}

/// As the form gives it, if a calendar can be made of it.
fn checked(mut asked: Asked) -> CommandResult<Asked> {
    let (year, month) = asked.order.first;
    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return Err(CommandError::new("invalid", "no calendar begins then"));
    }
    for text in [&mut asked.order.title, &mut asked.order.below] {
        *text = cover_text(text)?;
    }
    Ok(asked)
}

/// A title or the line below it as it is stored: without the blanks around it.
fn cover_text(text: &str) -> CommandResult<String> {
    let text = text.trim();
    if text.chars().count() > COVER_CHARS {
        let message = "a text of the cover is too long";
        let mut error = CommandError::new("calendar_too_long", message);
        error.most = Some(COVER_CHARS);
        return Err(error);
    }
    Ok(text.to_owned())
}

/// The bytes of the copies a run has made by now.
fn copied(folder: &Path) -> u64 {
    let files = std::fs::read_dir(folder.join(PHOTOS)).into_iter().flatten();
    let sizes = files.filter_map(|file| Some(file.ok()?.metadata().ok()?.len()));
    sizes.sum()
}

impl Calendars {
    pub fn new(data_dir: &Path, making: Arc<Making>) -> Calendars {
        Calendars {
            store: Store::at(data_dir),
            notes: Notes::at(data_dir, PENDING),
            data_dir: data_dir.to_owned(),
            making,
            pages: Pages::default(),
            models: LastModels::default(),
        }
    }

    /// Nothing while nobody is signed in. Calendars that cannot be read do not count:
    /// nobody knows whose they are.
    pub fn count(&self, scope: Scope) -> Count {
        let Ok(owner) = owner_of(scope) else {
            return Count::default();
        };
        let calendars = self.store.list(owner);
        let calendars = calendars.iter().filter(|entry| entry.state.is_some());
        let preset = self.store.preset(owner);
        Count {
            calendars: calendars.count(),
            own_days: preset.as_ref().map_or(0, |preset| preset.own.len()),
            days_unread: preset.is_err(),
        }
    }

    fn preset(&self, scope: Scope) -> CommandResult<PresetView> {
        let owner = owner_of(scope)?;
        Ok(self.view(owner, self.store.preset(owner)?))
    }

    /// Stores what the page has and gives back what is stored. The account must not
    /// change meanwhile, here and wherever something is stored.
    fn set_preset(&self, scope: Scope, preset: &Preset) -> CommandResult<PresetView> {
        let owner = owner_of(scope)?;
        Ok(self.view(owner, self.store.set_preset(owner, preset)?))
    }

    fn view(&self, owner: Option<Uuid>, preset: Preset) -> PresetView {
        let is_meant = owner.is_some_and(|user| self.are_meant_for(user));
        PresetView {
            preset,
            left_unread: is_meant && self.store.preset(None).is_err(),
        }
    }

    /// `calendar_no_space` if there may not be enough for the copies that are not made
    /// yet. If nobody knows, the disk will say so.
    fn check_room(&self, has: u64, free: FreeSpace) -> CommandResult<()> {
        let is_short = |free| free < ROOM.saturating_sub(has);
        match free(&self.data_dir).is_ok_and(is_short) {
            true => Err(CommandError::new(
                "calendar_no_space",
                "there is not enough free space for a calendar",
            )),
            false => Ok(()),
        }
    }

    /// Stores what a new calendar is to be made of, which is being made from now on.
    /// The next form begins with the same.
    pub(crate) fn begin(
        &self,
        scope: Scope,
        asked: Asked,
        free_space: FreeSpace,
    ) -> CommandResult<Started> {
        let owner = owner_of(scope)?;
        let asked = checked(asked)?;
        let free = self.making.free()?;
        self.check_room(0, free_space)?;
        let calendar = self.store.create(owner, &asked).map_err(failed)?;
        if let Err(e) = self.store.remember(owner, &asked) {
            eprintln!("error: the next calendar will not begin as this one: {e}");
        }
        let stop = free.begin(What::Calendar, calendar, owner);
        Ok(Started {
            calendar,
            owner,
            stop,
        })
    }

    /// Goes on with a calendar that is not finished.
    fn begin_again(
        &self,
        scope: Scope,
        calendar: Uuid,
        free_space: FreeSpace,
    ) -> CommandResult<Started> {
        let state = self.state(scope, calendar)?;
        if state.stage == Progress::Finished {
            return Err(failed(StoreError::Finished));
        }
        let free = self.making.free()?;
        match self.store.calendar(calendar) {
            // It only needs to be noted as finished.
            Ok(_) => {}
            Err(StoreError::Gone) => {
                self.check_room(copied(&self.store.folder(calendar)), free_space)?;
            }
            Err(e) => return Err(failed(e)),
        }
        let owner = state.owner;
        let stop = free.begin(What::Calendar, calendar, owner);
        Ok(Started {
            calendar,
            owner,
            stop,
        })
    }

    /// The thread of the calendar is over.
    pub(crate) fn end(&self) {
        self.making.end();
    }

    fn cancel(&self, scope: Scope) -> CommandResult<()> {
        self.making.cancel(What::Calendar, owner_of(scope)?);
        Ok(())
    }

    /// Notes how far the calendar is; returns that to be told.
    fn progress(&self, stage: &'static str, done: usize, total: usize) -> Option<RunningCalendar> {
        let step = Step { stage, done, total };
        let calendar = self.making.note(step)?;
        Some(RunningCalendar { calendar, step })
    }

    fn overview(&self, scope: Scope) -> CalendarsOverview {
        let Ok(owner) = owner_of(scope) else {
            return CalendarsOverview::default();
        };
        let running = self.making.of(What::Calendar, owner);
        let calendars = self.store.list(owner);
        CalendarsOverview {
            calendars: calendars.into_iter().map(Into::into).collect(),
            running: running.map(|(calendar, step)| RunningCalendar { calendar, step }),
        }
    }

    fn state(&self, scope: Scope, calendar: Uuid) -> CommandResult<CalendarState> {
        let owner = owner_of(scope)?;
        let state = self.store.state(calendar).map_err(failed)?;
        match state.owner == owner {
            true => Ok(state),
            false => Err(not_found()),
        }
    }

    /// A finished calendar of the open account.
    fn calendar(&self, scope: Scope, calendar: Uuid) -> CommandResult<Calendar> {
        self.state(scope, calendar)?;
        self.store.calendar(calendar).map_err(failed)
    }

    fn open(&self, scope: Scope, id: Uuid) -> CommandResult<OpenCalendar> {
        let owner = owner_of(scope)?;
        let entry = self.store.entry(id, owner).ok_or_else(not_found)?;
        // Tells also what is wrong with one that cannot be read.
        let state = self.store.state(id).map_err(failed)?;
        let calendar = match self.store.calendar(id) {
            Err(StoreError::Gone) if entry.unread.is_some() => {
                return Err(failed(StoreError::Damaged));
            }
            Err(StoreError::Gone) => None,
            calendar => Some(calendar.map_err(failed)?),
        };
        let list = self.store.preset(owner).map(|preset| preset.own);
        let undo = calendar.as_ref();
        let undo = undo.is_some_and(|calendar| self.store.can_undo(id, calendar));
        // Without it the calendar can be looked at and changed all the same.
        let proposal = self.store.proposal(id).ok();
        Ok(OpenCalendar {
            entry: entry.into(),
            asked: state.asked,
            remarks: state.remarks,
            undo,
            made: calendar.map(|calendar| forms::made(calendar, proposal.as_ref(), list)),
        })
    }

    /// Changes a finished calendar and gives it back; if that fails, nothing changed,
    /// but for `io`, as with a book.
    fn change(
        &self,
        scope: Scope,
        id: Uuid,
        change: impl FnOnce(&mut Calendar),
    ) -> CommandResult<OpenCalendar> {
        self.changeable(scope, id)?;
        let changed = self.store.change(id, |calendar| {
            change(calendar);
            Ok(())
        });
        changed.map_err(failed)?;
        self.open(scope, id)
    }

    /// Takes over what changed in the list of days since. Codes: as for the list.
    fn take_days(&self, scope: Scope, id: Uuid) -> CommandResult<OpenCalendar> {
        let list = self.store.preset(owner_of(scope)?)?.own;
        self.change(scope, id, |calendar| calendar.take_days(&list))
    }

    /// The holidays of this calendar, and which of its own days it does not show.
    fn set_days(
        &self,
        scope: Scope,
        id: Uuid,
        holidays: Holidays,
        mut hidden: BTreeSet<Uuid>,
    ) -> CommandResult<OpenCalendar> {
        self.change(scope, id, |calendar| {
            hidden.retain(|id| calendar.own.iter().any(|day| day.id == *id));
            calendar.holidays = holidays;
            calendar.hidden = hidden;
        })
    }

    fn delete(&self, scope: Scope, id: Uuid) -> CommandResult<()> {
        // Finds also one whose state cannot be read.
        let entry = self.store.entry(id, owner_of(scope)?);
        entry.ok_or_else(not_found)?;
        if self.making.is_making(id) {
            return Err(busy());
        }
        self.store.delete(id).map_err(failed)
    }
}
