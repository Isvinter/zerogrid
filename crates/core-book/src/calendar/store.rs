//! The calendars on the disk, beside the books and with the same care: each in
//! a folder of its own, `calendars/<id>/{state,done,calendar,proposal}.json`, the
//! [`steps`] back and its pictures. Between them are the lists of birthdays, see
//! [`own_days`](super::own_days). Only the user may read the JSON files.

mod added;
mod asked;
mod copied;
mod steps;

use std::fmt;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use self::added::{FoundPhoto, NewPhoto};
pub use self::asked::{Asked, Period, Sources};
pub(crate) use self::copied::{Link, take_along};

use super::make::tidy_copies;
use super::{CALENDAR_VERSION, Calendar, Page, page_key};
use crate::folders::{self, Folders, Readers, alone};
use crate::store::{Progress, StoreError, Unread, Why, now_ms};
use crate::work::Done;

/// Of all files of a folder but the calendar and its proposal.
const STATE_VERSION: u32 = 1;
const STATE: &str = "state.json";
const DONE: &str = "done.json";
const CALENDAR: &str = "calendar.json";
/// The calendar as it was made; no edit changes it.
const PROPOSAL: &str = "proposal.json";

/// The folder `calendars`. As [`Store`](crate::Store), any number of these can
/// be used side by side in one program.
#[derive(Debug, Clone)]
pub struct Calendars {
    pub(super) folders: Folders,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarState {
    pub version: u32,
    /// `None`: made without an account.
    pub owner: Option<Uuid>,
    pub asked: Asked,
    pub created_ms: i64,
    /// From when a number of months is counted back, if not from then: for a copy that
    /// is when the first one was made.
    #[serde(default)]
    pub counted_from_ms: Option<i64>,
    pub stage: Progress,
    /// What the user should know about how the calendar was made.
    pub remarks: Vec<String>,
}

/// Only how many remarks: they may name files.
impl fmt::Debug for CalendarState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CalendarState")
            .field("version", &self.version)
            .field("owner", &self.owner)
            .field("asked", &self.asked)
            .field("created_ms", &self.created_ms)
            .field("stage", &self.stage)
            .field("remarks", &self.remarks.len())
            .finish()
    }
}

impl CalendarState {
    /// The day the period it was asked for ends with.
    pub fn counted_from_ms(&self) -> i64 {
        self.counted_from_ms.unwrap_or(self.created_ms)
    }
}

/// How a run that was not over goes on, see [`Calendars::begin_again`].
#[derive(PartialEq)]
pub enum Again {
    /// From what was kept.
    GoOn(Asked, Box<Done>),
    /// The calendar is there: the program ended within [`Calendars::finish`],
    /// which only has to be called again, with this one.
    Made(Box<Calendar>),
}

/// Without what is done: it names the files that cannot be read.
impl fmt::Debug for Again {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Again::GoOn(asked, _) => f.debug_tuple("GoOn").field(asked).finish_non_exhaustive(),
            Again::Made(calendar) => f.debug_tuple("Made").field(calendar).finish(),
        }
    }
}

/// A calendar in the list.
#[derive(Clone, PartialEq)]
pub struct CalendarEntry {
    pub id: Uuid,
    /// `None`: it cannot be read, so nobody knows whose calendar it is.
    pub state: Option<CalendarState>,
    /// Why something of it cannot be read, if so.
    pub unread: Option<Unread>,
    pub title: String,
    /// The [`page_key`] of its cover, once there is a calendar.
    pub cover: Option<String>,
}

/// Without the title, which is private.
impl fmt::Debug for CalendarEntry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CalendarEntry")
            .field("id", &self.id)
            .field("state", &self.state)
            .field("unread", &self.unread)
            .field("cover", &self.cover)
            .finish_non_exhaustive()
    }
}

impl Calendars {
    /// Also clears away what a crash left of writing, making or deleting one.
    pub fn at(data_dir: &Path) -> Calendars {
        Calendars {
            folders: Folders::at(data_dir.join("calendars"), Readers::OnlyTheUser),
        }
    }

    /// Those of `owner`, the newest first, and all of which nobody knows whose
    /// they are.
    pub fn list(&self, owner: Option<Uuid>) -> Vec<CalendarEntry> {
        let ids = self.folders.newest_first();
        ids.into_iter()
            .filter_map(|id| self.entry(id, owner))
            .collect()
    }

    /// One of the list; `None` if it is somebody else's, or no calendar.
    pub fn entry(&self, id: Uuid, owner: Option<Uuid>) -> Option<CalendarEntry> {
        alone(id, || self.look_at(id, owner))
    }

    fn look_at(&self, id: Uuid, owner: Option<Uuid>) -> Option<CalendarEntry> {
        let unread = |why| CalendarEntry {
            id,
            state: None,
            unread: Some(why),
            title: String::new(),
            cover: None,
        };
        let state = match self.state(id) {
            Ok(state) if state.owner == owner => state,
            Ok(_) => return None,
            Err(StoreError::Gone) => {
                // With none of them it is not a damaged calendar.
                let folder = self.folder(id);
                let files = [DONE, CALENDAR, PROPOSAL];
                let some = files.iter().any(|file| folder.join(file).exists());
                return some.then(|| unread(Unread::Damaged));
            }
            Err(error) => return Some(unread(error.into())),
        };
        let (title, cover, unread) = match self.calendar(id) {
            Ok(calendar) => {
                let cover = page_key(&calendar, Page::Cover);
                (calendar.title, Some(cover), None)
            }
            Err(error) => {
                // One that is not made yet is not damaged.
                let is_open = state.stage != Progress::Finished;
                let is_fine = is_open && matches!(error, StoreError::Gone);
                let why = (!is_fine).then(|| error.into());
                (state.asked.order.title.clone(), None, why)
            }
        };
        Some(CalendarEntry {
            id,
            state: Some(state),
            unread,
            title,
            cover,
        })
    }

    /// Stores what a calendar is to be made of; there is none yet.
    pub fn create(&self, owner: Option<Uuid>, asked: &Asked) -> Result<Uuid, StoreError> {
        let state = CalendarState {
            version: STATE_VERSION,
            owner,
            asked: asked.clone(),
            created_ms: now_ms(),
            counted_from_ms: None,
            stage: Progress::Unfinished(Why::Stopped),
            remarks: Vec::new(),
        };
        self.folders
            .add(|new, _| self.folders.write(new, STATE, &state))
    }

    /// Where its pictures are: the copies in `photos`.
    pub fn folder(&self, id: Uuid) -> PathBuf {
        self.folders.folder(id)
    }

    pub fn state(&self, id: Uuid) -> Result<CalendarState, StoreError> {
        let file = self.folder(id).join(STATE);
        folders::read_version(&file, STATE_VERSION..=STATE_VERSION)
    }

    /// To be told when a run begins again or ends without a calendar.
    pub fn set_stage(
        &self,
        id: Uuid,
        stage: Progress,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        alone(id, || {
            let state = CalendarState {
                stage,
                remarks,
                ..self.state(id)?
            };
            self.write_lasting(id, STATE, &state)
        })
    }

    /// What was kept last; nothing yet for a new calendar.
    pub fn done(&self, id: Uuid) -> Result<Done, StoreError> {
        self.state(id)?;
        match folders::read(&self.folder(id).join(DONE)) {
            Err(StoreError::Gone) => Ok(Done::default()),
            done => done,
        }
    }

    /// Called after every photo and mark, so the folder is not synced: a power
    /// cut may bring back an older, whole `Done`.
    pub fn keep(&self, id: Uuid, done: &Done) -> Result<(), StoreError> {
        alone(id, || {
            // Only into the folder of a calendar.
            self.state(id)?;
            self.folders.write(&self.folder(id), DONE, done)
        })
    }

    /// Photos that could not be read are tried again: their disk may be there now.
    pub fn begin_again(&self, id: Uuid) -> Result<Again, StoreError> {
        let state = self.state(id)?;
        if state.stage == Progress::Finished {
            return Err(StoreError::Finished);
        }
        match self.calendar(id) {
            Ok(calendar) => return Ok(Again::Made(Box::new(calendar))),
            Err(StoreError::Gone) => {}
            Err(error) => return Err(error),
        }
        let mut done = self.done(id)?;
        done.unreadable.clear();
        Ok(Again::GoOn(state.asked, Box::new(done)))
    }

    /// Stores the calendar as `produce_calendar` made it, also as the proposal,
    /// and then removes the copies it does not need (see `tidy_copies`), before
    /// anybody can change it. A finished calendar is refused. If one is there
    /// although the run was not over, because the program ended in here, that one
    /// stays: it may have been changed since.
    pub fn finish(
        &self,
        id: Uuid,
        calendar: &Calendar,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        alone(id, || {
            let state = self.state(id)?;
            match self.calendar(id) {
                Ok(_) if state.stage == Progress::Finished => return Err(StoreError::Finished),
                Ok(_) => {}
                Err(StoreError::Gone) => self.write_new(id, calendar)?,
                Err(error) => return Err(error),
            }
            self.tidy_unchanged(id);
            let state = CalendarState {
                stage: Progress::Finished,
                remarks,
                ..state
            };
            self.write_lasting(id, STATE, &state)
        })
    }

    fn write_new(&self, id: Uuid, calendar: &Calendar) -> Result<(), StoreError> {
        match self.proposal(id) {
            Ok(_) | Err(StoreError::Gone) => {}
            Err(error) => return Err(error),
        }
        let calendar = Calendar {
            id,
            ..calendar.clone()
        };
        // The proposal first, so that no calendar is ever without one.
        self.write_lasting(id, PROPOSAL, &calendar)?;
        self.write_lasting(id, CALENDAR, &calendar)
    }

    /// Copies that stay by mistake only take room.
    fn tidy_unchanged(&self, id: Uuid) {
        if let (Ok(mut calendar), Ok(proposal)) = (self.calendar(id), self.proposal(id))
            && calendar == proposal
            // One that was changed and changed back may need more.
            && self.steps(id).is_ok_and(|steps| steps.is_empty())
        {
            let _ = tidy_copies(&mut calendar, &self.folder(id));
        }
    }

    /// [`StoreError::Gone`] also if it is not finished.
    pub fn calendar(&self, id: Uuid) -> Result<Calendar, StoreError> {
        let file = self.folder(id).join(CALENDAR);
        folders::read_version(&file, CALENDAR_VERSION..=CALENDAR_VERSION)
    }

    /// The calendar as it was made.
    pub fn proposal(&self, id: Uuid) -> Result<Calendar, StoreError> {
        let file = self.folder(id).join(PROPOSAL);
        folders::read_version(&file, CALENDAR_VERSION..=CALENDAR_VERSION)
    }

    /// Also deletes a damaged calendar.
    pub fn delete(&self, id: Uuid) -> Result<(), StoreError> {
        alone(id, || self.folders.remove(id))
    }

    /// Those without an owner become `user`'s, and so do the birthdays; returns
    /// how many calendars. Tries all, even if one fails; an error too if they
    /// cannot be looked for.
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError> {
        let claimed = self.for_all_of(None, |id, mut state| {
            state.owner = Some(user);
            self.write_lasting(id, STATE, &state)
        });
        let preset = self.claim_preset(user);
        claimed.and_then(|count| preset.map(|()| count))
    }

    /// Deletes the calendars of `user`, and the birthdays, also if they cannot be
    /// read. Fails as [`Calendars::claim`] does.
    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError> {
        let deleted = self.for_all_of(Some(user), |id, _| self.folders.remove(id));
        let preset = self.delete_preset(user);
        deleted.and_then(|count| preset.map(|()| count))
    }

    /// How many of `owner` it was done to. Those whose state is damaged are
    /// nobody's.
    fn for_all_of(
        &self,
        owner: Option<Uuid>,
        work: impl Fn(Uuid, CalendarState) -> Result<(), StoreError>,
    ) -> Result<usize, StoreError> {
        self.folders.for_all(|id| match self.state(id) {
            Ok(state) if state.owner == owner => work(id, state).map(|()| true),
            Err(StoreError::Io(why)) => Err(StoreError::Io(why)),
            _ => Ok(false),
        })
    }

    fn write_lasting<T: Serialize + DeserializeOwned>(
        &self,
        id: Uuid,
        name: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        self.folders.write_lasting(&self.folder(id), name, value)
    }
}

#[cfg(test)]
pub(super) mod tests;
