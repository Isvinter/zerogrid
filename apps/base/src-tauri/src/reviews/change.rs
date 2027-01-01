//! What the user changes in a finished review.

use std::sync::PoisonError;

use core_book::calendar::{FoundPhoto, NewPhoto};
use core_book::review::{Review, ReviewEdit, ReviewTold, told_anew};
use core_storage::Scope;
use uuid::Uuid;

use super::forms::{self, Made, OpenReview};
use super::gathered::Sources;
use super::{Reviews, TOO_LONG, account_changed, failed};
use crate::books::owner_of;
use crate::calendars::{cover_text, short_text};
use crate::error::CommandResult;
use crate::making::{FreeSpace, busy};
use crate::page_photos::NoPhoto;

/// The most characters the text of a chapter may have.
pub(super) const TEXT_CHARS: usize = 600;

const NO_PHOTO: NoPhoto = NoPhoto {
    gone: "review_photo_gone",
    unreadable: "review_photo",
    failed,
};

impl Reviews {
    /// A book of the open account that can be changed now.
    pub(super) fn changeable_book(&self, scope: Scope, id: Uuid) -> CommandResult<Review> {
        self.state(scope, id)?;
        // It is there a moment before its run is over, which looks for changes.
        if self.making.is_making(id) {
            return Err(busy());
        }
        self.store.review(id).map_err(failed)
    }

    /// Changes a book and gives it back; if that fails, nothing changed, but for `io`, as
    /// with a calendar. The first change of one that was stored without what its strips are
    /// told from takes some seconds: that is gathered now.
    pub(super) fn change_book(
        &self,
        from: &Sources,
        id: Uuid,
        edit: ReviewEdit,
    ) -> CommandResult<OpenReview> {
        self.change_book_while(from, id, edit, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn change_book_while(
        &self,
        from: &Sources,
        id: Uuid,
        edit: ReviewEdit,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<OpenReview> {
        let edit = checked(edit)?;
        let scope = from.scope();
        let review = self.changeable_book(scope, id)?;
        // Nobody has to wait for these, so the account may change meanwhile.
        let new = self.new_photo(from, scope, &review, &edit)?;
        let mut alone = None;
        let mut told = None;
        if !self.is_told(id)? {
            // The next click need not gather all once more.
            alone = Some(self.telling.lock().unwrap_or_else(PoisonError::into_inner));
            if !self.is_told(id)? {
                told = Some(self.told_now(from, scope, &review)?);
            }
        }
        meanwhile();
        let _job = from.accounts.job();
        if from.scope() != scope {
            return Err(account_changed());
        }
        self.changeable_book(scope, id)?;
        self.store.edit(id, edit, new, told).map_err(failed)?;
        drop(alone);
        self.open_of(scope, id)
    }

    /// Reads in the photo a change puts into the book, if it is a new one.
    fn new_photo(
        &self,
        from: &Sources,
        scope: Scope,
        review: &Review,
        edit: &ReviewEdit,
    ) -> CommandResult<Option<NewPhoto>> {
        let Some((photo, ..)) = edit.brings() else {
            return Ok(None);
        };
        if review.photos.contains_key(&photo) {
            return Ok(None);
        }
        let owner = owner_of(scope)?;
        let found = from.photos.found(from.app, owner, photo, from.zone)?;
        let copy = |found: &FoundPhoto| self.store.new_photo(review.id, found);
        NO_PHOTO.read_in(found, copy).map(Some)
    }

    fn is_told(&self, id: Uuid) -> CommandResult<bool> {
        Ok(self.store.told(id).map_err(failed)?.is_some())
    }

    /// What a book is told from that nobody kept it for. What is not there any more of its
    /// year is missing. Takes some seconds, and is not done while something is being made.
    pub(super) fn told_now(
        &self,
        from: &Sources,
        scope: Scope,
        review: &Review,
    ) -> CommandResult<ReviewTold> {
        if self.making.is_busy() {
            return Err(busy());
        }
        let asked = self.state(scope, review.id)?.asked;
        let list = self.store.outline(review.id).map_err(failed)?;
        let gathered = from.gather(scope, &asked, &self.data_dir)?;
        let (input, ground) = (&gathered.input, gathered.maps.ground());
        Ok(told_anew(review, &list.outline, input, ground))
    }

    /// Takes back the last change; if there is none, the book stays as it is.
    pub(super) fn undo(&self, scope: Scope, id: Uuid) -> CommandResult<OpenReview> {
        self.changeable_book(scope, id)?;
        self.store.undo(id).map_err(failed)?;
        self.open_of(scope, id)
    }

    /// Makes a second book and gives that back. Without a title it has that of the first.
    pub(super) fn copy(
        &self,
        scope: Scope,
        id: Uuid,
        title: &str,
        free_space: FreeSpace,
    ) -> CommandResult<OpenReview> {
        let title = cover_text(title, TOO_LONG)?;
        self.changeable_book(scope, id)?;
        // If nobody knows, the disk will say so.
        let has_room = |bytes| free_space(&self.data_dir).map_or(true, |free| free > bytes);
        let copy = self.store.copy(id, title, &has_room).map_err(failed)?;
        self.open_of(scope, copy)
    }

    /// What there is to see of a book, and whether a change can be taken back.
    pub(super) fn book_form(&self, review: &Review) -> (Made, bool) {
        // Without it nothing can be put back, but all else goes on.
        let proposal = self.store.proposal(review.id).ok();
        let made = forms::made(review, proposal.as_ref());
        (made, self.store.can_undo(review.id, review))
    }
}

/// With the texts as they are stored.
fn checked(edit: ReviewEdit) -> CommandResult<ReviewEdit> {
    let line = |text: String| cover_text(&text, TOO_LONG);
    Ok(match edit {
        ReviewEdit::Title(text) => ReviewEdit::Title(line(text)?),
        ReviewEdit::Below(text) => ReviewEdit::Below(line(text)?),
        ReviewEdit::ChapterTitle { chapter, title } => ReviewEdit::ChapterTitle {
            chapter,
            title: title.map(line).transpose()?,
        },
        ReviewEdit::ChapterText { chapter, text } => {
            let text = text.map(|text| short_text(&text, TEXT_CHARS, TOO_LONG));
            ReviewEdit::ChapterText {
                chapter,
                text: text.transpose()?,
            }
        }
        ReviewEdit::Place {
            chapter,
            page,
            place,
        } => ReviewEdit::Place {
            chapter,
            page,
            place: place.map(line).transpose()?,
        },
        edit => edit,
    })
}
