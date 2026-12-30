//! Changing a calendar, and taking that back step by step. Before each change the
//! calendar goes whole into a file of its own, `step-<n>.json`; the highest number is
//! the latest. If the program ends between the two, that step is as the calendar is
//! and does not count.

use std::collections::BTreeSet;
use std::fs;
use std::io;

use uuid::Uuid;

use super::{CALENDAR, Calendars, NewPhoto};
use crate::calendar::{
    CALENDAR_VERSION, Calendar, CalendarEdit, CalendarEditError, apply_calendar,
};
use crate::folders::{alone, id_of, read_version, sync_dir};
use crate::store::{PHOTOS, StoreError};

/// The most steps that can be taken back.
const MOST: usize = 50;

fn step_name(number: u64) -> String {
    format!("step-{number}.json")
}

impl Calendars {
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
            self.store_step(id, &before, &calendar)?;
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
            let before = self.calendar(id)?;
            let proposed = match self.proposal(id) {
                Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
                Err(_) if matches!(edit, CalendarEdit::AsProposed { .. }) => {
                    return Err(CalendarEditError::NoProposal.into());
                }
                // For all else it only says which photos to keep: then all.
                proposed => proposed.unwrap_or_else(|_| before.clone()),
            };
            let mut calendar = before.clone();
            let photos = self.folder(id).join(PHOTOS);
            let known = new.as_ref().and_then(|new| new.known_in(&before, &photos));
            let (edit, new) = match known {
                Some(known) => (edit.bringing(known), None),
                None => (edit, new),
            };
            if let Some(new) = &new {
                new.make_known(&mut calendar, &edit);
            }
            apply_calendar(&mut calendar, &proposed, edit)?;
            if let Some(new) = new.filter(|new| calendar.photos.contains_key(&new.id)) {
                // Before the calendar that names it.
                new.put_into(&photos)?;
            }
            self.store_step(id, &before, &calendar)?;
            Ok(calendar)
        })
    }

    /// Takes back the last change that is kept, of any kind, and gives the calendar
    /// back; `None` if there is none.
    pub fn undo(&self, id: Uuid) -> Result<Option<Calendar>, StoreError> {
        alone(id, || {
            self.state(id)?;
            let now = self.calendar(id)?;
            let Some((number, before)) = self.last_step(id, &now)? else {
                return Ok(None);
            };
            // Those above it are as the calendar is now, and do not count. But they would
            // once it is another one, so they go before; if they cannot, nothing is
            // taken back.
            let numbers = self.steps(id)?.into_iter().rev();
            for above in numbers.take_while(|other| *other > number) {
                fs::remove_file(self.folder(id).join(step_name(above)))?;
            }
            self.write_lasting(id, CALENDAR, &before)?;
            // It is as the calendar is by now; should it stay, it does not count.
            self.remove_steps(id, [number].into_iter());
            self.remove_unneeded(id, &before);
            Ok(Some(before))
        })
    }

    /// Whether there is a change to be taken back from `now`, the calendar as it is.
    pub fn can_undo(&self, id: Uuid, now: &Calendar) -> bool {
        self.last_step(id, now).is_ok_and(|step| step.is_some())
    }

    /// To be called within [`alone`]. Nothing is stored if both are the same.
    fn store_step(&self, id: Uuid, before: &Calendar, now: &Calendar) -> Result<(), StoreError> {
        if now == before {
            return Ok(());
        }
        let numbers = self.steps(id)?;
        let last = numbers.last().copied();
        // One that is as the calendar is was not finished: it does again.
        let is_kept = last.is_some_and(|last| self.step(id, last).is_ok_and(|s| s == *before));
        if !is_kept {
            let next = step_name(last.map_or(0, |last| last + 1));
            self.folders.write(&self.folder(id), &next, before)?;
        }
        // Makes the names of both files last.
        self.write_lasting(id, CALENDAR, now)?;
        let count = numbers.len() + usize::from(!is_kept);
        self.remove_steps(id, numbers.into_iter().take(count.saturating_sub(MOST)));
        self.remove_unneeded(id, now);
        Ok(())
    }

    /// The numbers of the steps, the oldest first.
    pub(super) fn steps(&self, id: Uuid) -> io::Result<Vec<u64>> {
        let mut numbers = Vec::new();
        for entry in fs::read_dir(self.folder(id))? {
            let name = entry?.file_name();
            let number = name.to_str().and_then(|name| name.strip_prefix("step-"));
            let number = number.and_then(|name| name.strip_suffix(".json"));
            numbers.extend(number.and_then(|number| number.parse::<u64>().ok()));
        }
        numbers.sort_unstable();
        Ok(numbers)
    }

    fn step(&self, id: Uuid, number: u64) -> Result<Calendar, StoreError> {
        let file = self.folder(id).join(step_name(number));
        read_version(&file, CALENDAR_VERSION..=CALENDAR_VERSION)
    }

    /// The latest step that is another calendar than `now`. Behind one that cannot be
    /// read there is none.
    fn last_step(&self, id: Uuid, now: &Calendar) -> Result<Option<(u64, Calendar)>, StoreError> {
        for number in self.steps(id)?.into_iter().rev().take(MOST) {
            match self.step(id, number) {
                Ok(step) if step == *now => {}
                Ok(step) => return Ok(Some((number, step))),
                Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
                Err(_) => return Ok(None),
            }
        }
        Ok(None)
    }

    /// Those that stay by mistake are too old to count, or go the next time.
    fn remove_steps(&self, id: Uuid, numbers: impl Iterator<Item = u64>) {
        for number in numbers {
            let _ = fs::remove_file(self.folder(id).join(step_name(number)));
        }
    }

    /// Removes the copies that neither `now`, the stored calendar, nor its proposal nor
    /// a step names. Copies that stay by mistake only take room, so in doubt they do.
    fn remove_unneeded(&self, id: Uuid, now: &Calendar) {
        let copies = self.folder(id).join(PHOTOS);
        let is_named = |of: &Calendar, id: &Uuid| of.photos.contains_key(id);
        let mut others = BTreeSet::new();
        for entry in fs::read_dir(&copies).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let photo = name.to_str().and_then(|name| name.strip_suffix(".jpg"));
            others.extend(photo.and_then(id_of).filter(|id| !is_named(now, id)));
        }
        if others.is_empty() {
            return;
        }
        let Ok(proposal) = self.proposal(id) else {
            return;
        };
        others.retain(|id| !is_named(&proposal, id));
        let Ok(mut numbers) = self.steps(id) else {
            return;
        };
        while let Some(number) = numbers.pop().filter(|_| !others.is_empty()) {
            match self.step(id, number) {
                Ok(step) => others.retain(|id| !is_named(&step, id)),
                Err(StoreError::Io(_)) => return,
                // Nobody gets behind this one any more.
                Err(_) => {
                    numbers.push(number);
                    self.remove_steps(id, numbers.drain(..));
                }
            }
        }
        // A power cut must not bring back a step whose copies are gone.
        if others.is_empty() || sync_dir(&self.folder(id)).is_err() {
            return;
        }
        for photo in others {
            let _ = fs::remove_file(copies.join(format!("{photo}.jpg")));
        }
    }
}
