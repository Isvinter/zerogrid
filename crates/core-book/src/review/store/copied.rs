//! A new draft out of a finished review, which then goes its own way.

use std::fs;

use uuid::Uuid;

use super::state::OutlineFile;
use super::{DONE, OUTLINE, ReviewState, Reviews, STATE};
use crate::calendar::{Link, take_along};
use crate::folders::alone;
use crate::review::ReviewDone;
use crate::store::{PHOTOS, StoreError};

impl Reviews {
    /// A new draft of the same owner with the list, the copies and the marks of a finished
    /// review, which stays as it is; [`StoreError::Gone`] if there is no book. The photos
    /// take no room twice where the disk can do that: nothing ever writes into a copy, it is
    /// only replaced or removed. Else `has_room` is asked for so many bytes, and
    /// [`StoreError::NoSpace`] if not.
    ///
    /// It has no texts, as those depend on the list, and no map. What of copies and marks
    /// is not there or cannot be read, the run makes again.
    pub fn draft_of(&self, id: Uuid, has_room: &dyn Fn(u64) -> bool) -> Result<Uuid, StoreError> {
        self.draft_with(id, has_room, &|from, to| fs::hard_link(from, to))
    }

    pub(super) fn draft_with(
        &self,
        id: Uuid,
        has_room: &dyn Fn(u64) -> bool,
        link: Link,
    ) -> Result<Uuid, StoreError> {
        // Nobody else knows the new one, so waiting for both cannot end in a knot.
        alone(id, || {
            let state = self.state(id)?;
            let review = self.review(id)?;
            let outline = OutlineFile::from(self.outline(id)?);
            let photos = match self.done(id) {
                Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
                done => done.unwrap_or_default().photos.of_photos(),
            };
            let done = ReviewDone {
                photos,
                ..ReviewDone::default()
            };
            let copies = self.folder(id).join(PHOTOS);
            let names = review.photos.keys().map(|photo| format!("{photo}.jpg"));
            let names: Vec<String> = names.filter(|name| copies.join(name).is_file()).collect();
            self.folders.add(|new, _| {
                take_along(&names, &copies, &new.join(PHOTOS), has_room, link)?;
                self.folders.write(new, OUTLINE, &outline)?;
                if done != ReviewDone::default() {
                    self.folders.write(new, DONE, &done)?;
                }
                let state = ReviewState::draft(state.owner, state.asked);
                self.folders.write(new, STATE, &state)
            })
        })
    }
}
