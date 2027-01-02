//! A second review out of a finished one, which then goes its own way: a draft with its list,
//! or a book with all changes.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::Path;

use uuid::Uuid;

use super::kept::reliefs;
use super::state::OutlineFile;
use super::{
    DONE, FINISHED, OUTLINE, PROPOSAL, REVIEW, ReviewState, Reviews, STATE, TOLD, if_known,
};
use crate::calendar::{Link, take_along};
use crate::folders::{alone, sync_dir};
use crate::review::map::is_relief;
use crate::review::{Review, ReviewDone};
use crate::store::{PHOTOS, StoreError, now_ms};

impl Reviews {
    /// A finished review of the same owner with all changes, how it was made, its list, what
    /// it is told from and what is known of its photos, but without the steps. Without a
    /// letter in `title` it keeps the one it has. Its pictures take no room twice where the
    /// disk can do that, and `has_room` is asked as in [`Reviews::draft_of`].
    ///
    /// What is damaged beside the book is so in the copy, but for how it was made, which the
    /// copy does without then.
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
            let review = self.review(id)?;
            let proposal = if_known(self.proposal(id))?;
            let done = if_known(self.done(id))?;
            let folder = self.folder(id);
            let both = || [&review].into_iter().chain(&proposal);
            let photos = both().flat_map(|review| review.photos.keys());
            let photos = photos.map(|photo| format!("{PHOTOS}/{photo}.jpg"));
            let reliefs = both().flat_map(reliefs).map(str::to_owned);
            // Without a relief the map is set all the same.
            let reliefs = reliefs.filter(|name| is_relief(name) && folder.join(name).is_file());
            let names: BTreeSet<String> = photos.chain(reliefs).collect();
            let names: Vec<String> = names.into_iter().collect();
            self.folders.add(|new, new_id| {
                take_along(&names, &folder, new, has_room, link)?;
                sync_dir(&new.join(PHOTOS))?;
                if let Some(proposal) = &proposal {
                    let proposal = Review {
                        id: new_id,
                        ..proposal.clone()
                    };
                    self.folders.write(new, PROPOSAL, &proposal)?;
                }
                let mut review = Review {
                    id: new_id,
                    ..review.clone()
                };
                if !title.trim().is_empty() {
                    review.cover.title = title;
                }
                self.folders.write(new, REVIEW, &review)?;
                for name in [OUTLINE, TOLD] {
                    take_file(name, &folder, new)?;
                }
                match &done {
                    // The texts belong to how it was made.
                    Some(done) => {
                        let done = of_photos(done);
                        if done != ReviewDone::default() {
                            self.folders.write(new, DONE, &done)?;
                        }
                    }
                    // So what it was made without is not offered without a word.
                    None => take_file(DONE, &folder, new)?,
                }
                let state = ReviewState {
                    created_ms: now_ms(),
                    stage: FINISHED,
                    ..state
                };
                self.folders.write(new, STATE, &state)
            })
        })
    }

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
            let done = of_photos(&if_known(self.done(id))?.unwrap_or_default());
            // Not what the user found for the book: the list knows nothing of that.
            let made = if_known(self.proposal(id))?.unwrap_or(review);
            let copies = self.folder(id).join(PHOTOS);
            let names = made.photos.keys().map(|photo| format!("{photo}.jpg"));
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

/// Without texts: those depend on more than the photos.
fn of_photos(done: &ReviewDone) -> ReviewDone {
    ReviewDone {
        photos: done.photos.of_photos(),
        ..ReviewDone::default()
    }
}

/// Takes a file along as it is, also one that is damaged or newer; what is not there is not
/// there then either.
fn take_file(name: &str, from: &Path, to: &Path) -> Result<(), StoreError> {
    let copy = to.join(name);
    match fs::copy(from.join(name), &copy) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::StorageFull => Err(StoreError::NoSpace),
        copied => {
            copied?;
            Ok(File::open(copy)?.sync_all()?)
        }
    }
}
