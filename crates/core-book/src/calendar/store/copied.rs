//! A second calendar out of one, which then goes its own way.

use std::fs::{self, File};
use std::io;
use std::path::Path;

use uuid::Uuid;

use super::{CALENDAR, CalendarState, Calendars, DONE, PROPOSAL, STATE};
use crate::calendar::Calendar;
use crate::folders::{alone, sync_dir};
use crate::store::{PHOTOS, Progress, StoreError, now_ms};
use crate::work::Done;

/// Gives a file a second name.
pub(crate) type Link<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

impl Calendars {
    /// A calendar of the same owner with all changes, what it was made as and what is
    /// known of the photos, but without the steps. Its photos take no room twice where the disk can do that:
    /// nothing ever writes into a copy, it is only replaced or removed. Else
    /// `has_room` is asked for so many bytes, and [`StoreError::NoSpace`] if not.
    pub fn copy(
        &self,
        id: Uuid,
        title: String,
        has_room: &dyn Fn(u64) -> bool,
    ) -> Result<Uuid, StoreError> {
        self.copy_with(id, title, has_room, &|from, to| fs::hard_link(from, to))
    }

    pub(super) fn copy_with(
        &self,
        id: Uuid,
        title: String,
        has_room: &dyn Fn(u64) -> bool,
        link: Link,
    ) -> Result<Uuid, StoreError> {
        // Nobody else knows the new one, so waiting for both cannot end in a knot.
        alone(id, || {
            let state = self.state(id)?;
            let calendar = self.calendar(id)?;
            let proposal = match self.proposal(id) {
                Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
                proposal => proposal.ok(),
            };
            let photos = self.folder(id).join(PHOTOS);
            self.folders.add(|new, new_id| {
                let named = proposal.iter().flat_map(|proposal| proposal.photos.keys());
                let mut names: Vec<&Uuid> = named.chain(calendar.photos.keys()).collect();
                names.sort_unstable();
                names.dedup();
                let names: Vec<String> = names.iter().map(|id| format!("{id}.jpg")).collect();
                take_along(&names, &photos, &new.join(PHOTOS), has_room, link)?;
                if let Some(proposal) = &proposal {
                    let proposal = Calendar {
                        id: new_id,
                        ..proposal.clone()
                    };
                    self.folders.write(new, PROPOSAL, &proposal)?;
                }
                let calendar = Calendar {
                    id: new_id,
                    title,
                    ..calendar.clone()
                };
                self.folders.write(new, CALENDAR, &calendar)?;
                match self.done(id) {
                    // Else the copy would offer again what this one was made without.
                    Ok(done) if done != Done::default() => {
                        self.folders.write(new, DONE, &done.of_photos())?;
                    }
                    Ok(_) => {}
                    // It cannot be read there either, so nothing is offered without a word.
                    // The calendar itself does not need it.
                    Err(_) => {
                        let _ = fs::copy(self.folder(id).join(DONE), new.join(DONE));
                    }
                }
                let state = CalendarState {
                    counted_from_ms: Some(state.counted_from_ms()),
                    created_ms: now_ms(),
                    stage: Progress::Finished,
                    ..state
                };
                self.folders.write(new, STATE, &state)
            })
        })
    }
}

/// Links the files into the folder `to`, or copies them from the first on that cannot
/// be linked. Then `has_room` is asked before, as [`Calendars::copy`] tells.
pub(crate) fn take_along(
    names: &[String],
    from: &Path,
    to: &Path,
    has_room: &dyn Fn(u64) -> bool,
    link: Link,
) -> Result<(), StoreError> {
    // A copy that is named is not there.
    let lost = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => StoreError::Damaged,
        io::ErrorKind::StorageFull => StoreError::NoSpace,
        _ => error.into(),
    };
    let is_linked = |name: &&String| link(&from.join(name), &to.join(name)).is_ok();
    let linked = names.iter().take_while(is_linked).count();
    let mut bytes = 0;
    for name in &names[linked..] {
        bytes += fs::metadata(from.join(name)).map_err(lost)?.len();
    }
    if bytes > 0 && !has_room(bytes) {
        return Err(StoreError::NoSpace);
    }
    for name in &names[linked..] {
        let copy = to.join(name);
        fs::copy(from.join(name), &copy).map_err(lost)?;
        File::open(copy)?.sync_all()?;
    }
    Ok(sync_dir(to)?)
}
