//! The reviews on the disk, beside the calendars and with the same care: each in a folder
//! of its own, `reviews/<id>/{state,outline,done,review,proposal,told}.json`, the steps back
//! of what was [`changed`], its copies in `photos` and the reliefs of its map. A review is a
//! list, and later also the book made from it. Only the user may read the JSON files.

mod changed;
mod copied;
mod kept;
mod state;

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

pub use self::state::{
    ReviewAgain, ReviewAsked, ReviewEntry, ReviewStage, ReviewState, StoredOutline,
};

use self::kept::{remove_unneeded, trimmed};
use self::state::OutlineFile;
use super::{
    OUTLINE_VERSION, REVIEW_VERSION, Review, ReviewDone, ReviewPage, ReviewTold, review_page_key,
};
use crate::folders::{self, Folders, Readers, alone};
use crate::store::{Progress, StoreError, Unread};

/// Of all files of a folder but the list, the review and its proposal.
const STATE_VERSION: u32 = 1;
const FINISHED: ReviewStage = ReviewStage::Book(Progress::Finished);
const STATE: &str = "state.json";
const OUTLINE: &str = "outline.json";
const DONE: &str = "done.json";
const REVIEW: &str = "review.json";
/// The review as it was made; no edit changes it.
const PROPOSAL: &str = "proposal.json";
/// What the strips of the book are told from.
const TOLD: &str = "told.json";

/// The folder `reviews`. As [`Calendars`](crate::calendar::Calendars), any number of these
/// can be used side by side in one program.
#[derive(Debug, Clone)]
pub struct Reviews {
    folders: Folders,
}

impl Reviews {
    /// Also clears away what a crash left of writing, making or deleting one.
    pub fn at(data_dir: &Path) -> Reviews {
        Reviews {
            folders: Folders::at(data_dir.join("reviews"), Readers::OnlyTheUser),
        }
    }

    /// Those of `owner`, the newest first, and all of which nobody knows whose they are.
    pub fn list(&self, owner: Option<Uuid>) -> Vec<ReviewEntry> {
        let ids = self.folders.newest_first();
        ids.into_iter()
            .filter_map(|id| self.entry(id, owner))
            .collect()
    }

    /// One of the list; `None` if it is somebody else's, or no review.
    pub fn entry(&self, id: Uuid, owner: Option<Uuid>) -> Option<ReviewEntry> {
        alone(id, || self.look_at(id, owner))
    }

    fn look_at(&self, id: Uuid, owner: Option<Uuid>) -> Option<ReviewEntry> {
        let nothing = ReviewEntry {
            id,
            state: None,
            unread: Some(Unread::Damaged),
            title: String::new(),
            cover: None,
            from: None,
            to: None,
            kind: None,
            pages: 0,
        };
        let state = match self.state(id) {
            Ok(state) if state.owner == owner => state,
            Ok(_) => return None,
            Err(StoreError::Gone) => {
                // With none of them it is not a damaged review.
                let folder = self.folder(id);
                let files = [OUTLINE, DONE, REVIEW, PROPOSAL, TOLD];
                let some = files.iter().any(|file| folder.join(file).exists());
                return some.then_some(nothing);
            }
            Err(error) => {
                return Some(ReviewEntry {
                    unread: Some(error.into()),
                    ..nothing
                });
            }
        };
        let order = &state.asked.order;
        let entry = ReviewEntry {
            title: order.title.clone(),
            from: Some(order.from),
            to: Some(order.to),
            kind: Some(order.kind),
            ..nothing
        };
        let entry = match self.review(id) {
            Ok(review) => ReviewEntry {
                unread: None,
                cover: Some(review_page_key(&review, ReviewPage::Cover)),
                pages: review.printed().len(),
                title: review.cover.title,
                ..entry
            },
            // Not made yet: so far the list is all there is.
            Err(StoreError::Gone) if state.stage != FINISHED => ReviewEntry {
                unread: self.outline(id).err().map(Unread::from),
                ..entry
            },
            Err(error) => ReviewEntry {
                unread: Some(error.into()),
                ..entry
            },
        };
        Some(ReviewEntry {
            state: Some(state),
            ..entry
        })
    }

    /// Stores a new list as a draft.
    pub fn create(
        &self,
        owner: Option<Uuid>,
        asked: &ReviewAsked,
        outline: &StoredOutline,
    ) -> Result<Uuid, StoreError> {
        let state = ReviewState::draft(owner, asked.clone());
        self.folders.add(|new, _| {
            let outline = OutlineFile::from(outline.clone());
            self.folders.write(new, OUTLINE, &outline)?;
            self.folders.write(new, STATE, &state)
        })
    }

    /// Where its pictures are: the copies in `photos`, and the reliefs.
    pub fn folder(&self, id: Uuid) -> PathBuf {
        self.folders.folder(id)
    }

    pub fn state(&self, id: Uuid) -> Result<ReviewState, StoreError> {
        let file = self.folder(id).join(STATE);
        folders::read_version(&file, STATE_VERSION..=STATE_VERSION)
    }

    /// The list, also that of a finished book.
    pub fn outline(&self, id: Uuid) -> Result<StoredOutline, StoreError> {
        let file = self.folder(id).join(OUTLINE);
        let file: OutlineFile = folders::read_version(&file, OUTLINE_VERSION..=OUTLINE_VERSION)?;
        Ok(file.into())
    }

    /// Reads, changes and stores the list in one go; changes of one review wait for each
    /// other. The stage stays, and once there is a book it is [`StoreError::Finished`]. If
    /// `change` fails or changes nothing, nothing is stored: so it can also give back why
    /// it was refused, as [`apply_outline`](super::apply_outline) does. It must not write to
    /// the same review through a [`Reviews`], nor look at it in the list: that would wait
    /// for ever.
    pub fn change_outline<T>(
        &self,
        id: Uuid,
        change: impl FnOnce(&mut StoredOutline) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        alone(id, || {
            if self.state(id)?.stage == FINISHED {
                return Err(StoreError::Finished);
            }
            match self.review(id) {
                // The program ended before the state said so.
                Ok(_) => return Err(StoreError::Finished),
                Err(StoreError::Gone) => {}
                Err(error) => return Err(error),
            }
            let before = self.outline(id)?;
            let mut outline = before.clone();
            let result = change(&mut outline)?;
            if outline != before {
                self.write_lasting(id, OUTLINE, &OutlineFile::from(outline))?;
            }
            Ok(result)
        })
    }

    /// To be told when a run begins or ends without a book.
    pub fn set_stage(
        &self,
        id: Uuid,
        stage: ReviewStage,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        alone(id, || {
            let state = ReviewState {
                stage,
                remarks,
                ..self.state(id)?
            };
            self.write_lasting(id, STATE, &state)
        })
    }

    /// What was kept last; nothing yet for a new review.
    pub fn done(&self, id: Uuid) -> Result<ReviewDone, StoreError> {
        self.state(id)?;
        match folders::read(&self.folder(id).join(DONE)) {
            Err(StoreError::Gone) => Ok(ReviewDone::default()),
            done => done,
        }
    }

    /// Called after every photo, mark and text, so the folder is not synced: a power cut
    /// may bring back an older, whole [`ReviewDone`].
    pub fn keep(&self, id: Uuid, done: &ReviewDone) -> Result<(), StoreError> {
        alone(id, || {
            // Only into the folder of a review.
            self.state(id)?;
            self.folders.write(&self.folder(id), DONE, done)
        })
    }

    /// How the book of a draft is begun, or goes on. Photos that could not be read are
    /// tried again: their disk may be there now.
    pub fn begin_again(&self, id: Uuid) -> Result<ReviewAgain, StoreError> {
        let state = self.state(id)?;
        if state.stage == FINISHED {
            return Err(StoreError::Finished);
        }
        match self.review(id) {
            Ok(review) => return Ok(ReviewAgain::Made(Box::new(review))),
            Err(StoreError::Gone) => {}
            Err(error) => return Err(error),
        }
        let mut done = self.done(id)?;
        done.photos.unreadable.clear();
        Ok(ReviewAgain::GoOn(state.asked, Box::new(done)))
    }

    /// Stores the review as `produce_review` made it, also as the proposal, but of the
    /// photos to choose from only the best (see `trimmed`), and then removes the pictures
    /// nobody needs, before anybody can change it. A finished review is refused. If one is
    /// there although the run was not over, because the program ended in here, that one
    /// stays. This is to be called again for that; a new one comes with what it is told
    /// from, see [`Self::finish_with`].
    pub fn finish(
        &self,
        id: Uuid,
        review: &Review,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        self.finish_with(id, review, None, None, remarks)
    }

    /// As [`Self::finish`]. `told`: as `produce_review` gave it. `list`: that the review was
    /// made from, if it is another than the stored one, which stays until the book is stored.
    pub fn finish_with(
        &self,
        id: Uuid,
        review: &Review,
        told: Option<&ReviewTold>,
        list: Option<StoredOutline>,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        alone(id, || {
            let state = self.state(id)?;
            match self.review(id) {
                Ok(_) if state.stage == FINISHED => return Err(StoreError::Finished),
                Ok(_) => {}
                Err(StoreError::Gone) => {
                    self.write_new(id, review, told)?;
                    if let Some(list) = list {
                        self.write_lasting(id, OUTLINE, &OutlineFile::from(list))?;
                    }
                }
                Err(error) => return Err(error),
            }
            if let (Ok(review), Ok(proposal)) = (self.review(id), self.proposal(id))
                // One that was changed already may need more.
                && self.steps(id).is_ok_and(|steps| steps.is_empty())
            {
                remove_unneeded([&review, &proposal], &self.folder(id));
            }
            let state = ReviewState {
                stage: FINISHED,
                remarks,
                ..state
            };
            self.write_lasting(id, STATE, &state)
        })
    }

    fn write_new(
        &self,
        id: Uuid,
        review: &Review,
        told: Option<&ReviewTold>,
    ) -> Result<(), StoreError> {
        match self.proposal(id) {
            Ok(_) | Err(StoreError::Gone) => {}
            Err(error) => return Err(error),
        }
        let review = Review {
            id,
            ..trimmed(review)
        };
        // Before anything goes: a book that cannot be stored costs nothing.
        self.may_tell_new(id)?;
        self.stepped(id).forget()?;
        self.tell_new(id, told)?;
        // These first, so that no review is ever without them.
        self.write_lasting(id, PROPOSAL, &review)?;
        self.write_lasting(id, REVIEW, &review)
    }

    /// The book. [`StoreError::Gone`] also if it is not finished.
    pub fn review(&self, id: Uuid) -> Result<Review, StoreError> {
        let file = self.folder(id).join(REVIEW);
        folders::read_version(&file, REVIEW_VERSION..=REVIEW_VERSION)
    }

    /// The book as it was made.
    pub fn proposal(&self, id: Uuid) -> Result<Review, StoreError> {
        let file = self.folder(id).join(PROPOSAL);
        folders::read_version(&file, REVIEW_VERSION..=REVIEW_VERSION)
    }

    /// With its list. Also deletes a damaged review.
    pub fn delete(&self, id: Uuid) -> Result<(), StoreError> {
        alone(id, || self.folders.remove(id))
    }

    /// Those without an owner become `user`'s; returns how many. Tries all, even if one
    /// fails; an error too if they cannot be looked for.
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError> {
        self.for_all_of(None, |id, mut state| {
            state.owner = Some(user);
            self.write_lasting(id, STATE, &state)
        })
    }

    /// Deletes the reviews of `user`. Fails as [`Reviews::claim`] does.
    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError> {
        self.for_all_of(Some(user), |id, _| self.folders.remove(id))
    }

    /// How many of `owner` it was done to. Those whose state is damaged are nobody's.
    fn for_all_of(
        &self,
        owner: Option<Uuid>,
        work: impl Fn(Uuid, ReviewState) -> Result<(), StoreError>,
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

/// What can be done without if it is not there, damaged or newer, but not if it cannot be
/// read now.
fn if_known<T>(read: Result<T, StoreError>) -> Result<Option<T>, StoreError> {
    match read {
        Err(StoreError::Io(why)) => Err(StoreError::Io(why)),
        read => Ok(read.ok()),
    }
}

#[cfg(test)]
mod tests;
