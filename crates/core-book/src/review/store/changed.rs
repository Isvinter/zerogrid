//! Changing a finished review, and taking that back, see [`crate::steps`]. What its strips
//! are told from is in `told.json`, which no edit changes.

use std::fs;
use std::io;

use uuid::Uuid;

use super::{PROPOSAL, REVIEW, Reviews, TOLD, if_known};
use crate::calendar::choice::Photos;
use crate::calendar::{FoundPhoto, NewPhoto};
use crate::folders::{alone, read_version};
use crate::review::{
    REVIEW_VERSION, Review, ReviewEdit, ReviewEditError, ReviewTold, TOLD_VERSION, ToldAnew,
    apply_review,
};
use crate::steps::{Stepped, Steps};
use crate::store::{PHOTOS, StoreError};

impl Stepped for Review {
    type Edit = ReviewEdit;
    const NOW: &'static str = REVIEW;
    const PROPOSAL: &'static str = PROPOSAL;
    const VERSION: u32 = REVIEW_VERSION;

    fn photos(&self) -> &Photos {
        &self.photos
    }

    fn photos_mut(&mut self) -> &mut Photos {
        &mut self.photos
    }

    fn exchanged(&self, edit: &ReviewEdit) -> Option<(Uuid, Option<Uuid>)> {
        let (with, page, field) = edit.brings()?;
        let there = self.fields_on(page).get(field).and_then(|(_, on)| *on);
        Some((with, there))
    }

    fn bringing(edit: ReviewEdit, photo: Uuid) -> ReviewEdit {
        edit.bringing(photo)
    }

    fn without_proposal(edit: &ReviewEdit) -> Option<StoreError> {
        let asks_for_it = match edit {
            ReviewEdit::AsProposed { .. } => true,
            ReviewEdit::Title(text) => text.trim().is_empty(),
            _ => false,
        };
        asks_for_it.then(|| ReviewEditError::NoProposal.into())
    }
}

impl Reviews {
    pub(super) fn stepped(&self, id: Uuid) -> Steps<'_, Review> {
        Steps::of(&self.folders, id)
    }

    /// Changes a review as the user wants it, with the photo that comes into it for that,
    /// and gives it back; what it was before is kept, see [`Reviews::undo`]. If the review
    /// has that photo already, under whatever id, it is that one which changes places.
    /// Changes of one review wait for each other. If nothing changes, nothing is stored.
    ///
    /// `told` is for a review that has none yet, see [`Reviews::told`]; else it does not
    /// count. If it is whole, it is stored with the change. Without any it is
    /// [`ReviewEditError::NotTold`] if the change tells something anew, and can be tried
    /// again with one. [`StoreError::Gone`] as long as there is no book.
    pub fn edit(
        &self,
        id: Uuid,
        edit: ReviewEdit,
        new: Option<&NewPhoto>,
        told: Option<ToldAnew>,
    ) -> Result<Review, StoreError> {
        alone(id, || {
            self.state(id)?;
            let (steps, before) = (self.stepped(id), self.review(id)?);
            let stored = self.read_told(id);
            let is_newer = matches!(stored, Err(StoreError::Newer));
            let stored = if_known(stored)?;
            let is_to_keep = !is_newer && told.as_ref().is_some_and(|anew| anew.is_whole);
            let is_to_keep = is_to_keep && stored.is_none();
            let told = stored.or(told.map(|anew| anew.told));
            let (review, new) = steps.edited(&before, edit, new, |review, proposed, edit| {
                Ok(apply_review(review, proposed, told.as_ref(), edit)?)
            })?;
            if let Some(told) = told.filter(|_| is_to_keep && review != before) {
                // Before the change: alone it changes nothing, and what was told from it
                // must not be told from another one later.
                self.folders.write(&self.folder(id), TOLD, &told)?;
            }
            steps.store(&before, &review, new)?;
            Ok(review)
        })
    }

    /// Takes back the last change that is kept and gives the review back; `None` if there
    /// is none.
    pub fn undo(&self, id: Uuid) -> Result<Option<Review>, StoreError> {
        alone(id, || {
            self.state(id)?;
            self.stepped(id).undo()
        })
    }

    /// Whether there is a change to be taken back from `now`, the review as it is.
    pub fn can_undo(&self, id: Uuid, now: &Review) -> bool {
        self.stepped(id).can_undo(now)
    }

    /// Copies and measures a photo for a finished review. Takes a while, and nobody waits
    /// for it meanwhile.
    pub fn new_photo(&self, id: Uuid, found: &FoundPhoto) -> Result<NewPhoto, StoreError> {
        // Only for what can be changed. What a crash leaves is cleared away.
        self.state(id)?;
        self.review(id)?;
        NewPhoto::of(found, &self.folder(id).join(PHOTOS))
    }

    /// What the strips of the book are told from. `None` if nobody kept it, as for one that
    /// was made before it could be changed, and also if it cannot be read: then
    /// [`told_anew`](crate::review::told_anew) gathers it again for [`Reviews::edit`], which
    /// writes over a damaged one, but never over one of a newer version.
    pub fn told(&self, id: Uuid) -> Result<Option<ReviewTold>, StoreError> {
        self.state(id)?;
        if_known(self.read_told(id))
    }

    fn read_told(&self, id: Uuid) -> Result<ReviewTold, StoreError> {
        let file = self.folder(id).join(TOLD);
        read_version(&file, TOLD_VERSION..=TOLD_VERSION)
    }

    /// Whether what is there may go for a book that is new: nothing of a newer version, and
    /// nothing that only cannot be read now.
    pub(super) fn may_tell_new(&self, id: Uuid) -> Result<(), StoreError> {
        match self.read_told(id) {
            Err(error @ (StoreError::Newer | StoreError::Io(_))) => Err(error),
            _ => Ok(()),
        }
    }

    /// For a book that is new: what is there is of another one, and may go.
    pub(super) fn tell_new(&self, id: Uuid, told: Option<&ReviewTold>) -> Result<(), StoreError> {
        let Some(told) = told else {
            return match fs::remove_file(self.folder(id).join(TOLD)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => Ok(removed?),
            };
        };
        self.folders.write(&self.folder(id), TOLD, told)
    }

    /// The numbers of the steps, the oldest first.
    pub(super) fn steps(&self, id: Uuid) -> io::Result<Vec<u64>> {
        self.stepped(id).numbers()
    }
}
