//! What the user changes in a finished review.

use std::sync::PoisonError;

use core_book::StoreError;
use core_book::calendar::{FoundPhoto, NewPhoto};
use core_book::review::ReviewEditError::NotTold;
use core_book::review::{Review, ReviewAsked, ReviewEdit, ToldAnew, recordings_away, told_anew};
use core_storage::Scope;
use uuid::Uuid;

use super::forms::{self, Made, OpenReview};
use super::gathered::{Gathered, Gathering, Sources};
use super::{Reviews, TOO_LONG, account_changed, failed};
use crate::books::owner_of;
use crate::calendars::{cover_text, short_text};
use crate::error::{CommandError, CommandResult};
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
    /// with a calendar. A change that tells something anew of a book that was stored without
    /// what that is told from takes some seconds: that is gathered now.
    pub(super) fn change_book(
        &self,
        from: &Sources,
        id: Uuid,
        edit: ReviewEdit,
    ) -> CommandResult<OpenReview> {
        let gather = |scope, asked: &ReviewAsked| from.gather(scope, asked, &self.data_dir);
        self.change_book_from((from, &gather), id, edit, || {})
    }

    /// With what gathers the year, and what happens `meanwhile`, for tests.
    pub(super) fn change_book_from(
        &self,
        (from, gather): (&Sources, &Gathering),
        id: Uuid,
        edit: ReviewEdit,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<OpenReview> {
        let edit = checked(edit)?;
        let scope = from.scope();
        let review = self.changeable_book(scope, id)?;
        // Nobody has to wait for this, so the account may change meanwhile.
        let new = self.new_photo(from, scope, &review, &edit)?;
        meanwhile();
        let change = |told| {
            let _job = from.accounts.job();
            if from.scope() != scope {
                return Err(account_changed());
            }
            self.changeable_book(scope, id)?;
            let changed = self.store.edit(id, edit.clone(), new.as_ref(), told);
            let is_untold = matches!(&changed, Err(StoreError::ReviewEdit(NotTold)));
            if is_untold {
                return Ok(None);
            }
            changed.map_err(failed)?;
            self.open_of(scope, id).map(Some)
        };
        if let Some(open) = change(None)? {
            return Ok(open);
        }
        // The next click need not gather all once more.
        let _alone = self.telling.lock().unwrap_or_else(PoisonError::into_inner);
        let is_told = self.store.told(id).map_err(failed)?.is_some();
        let told = match is_told {
            true => None,
            false if self.making.is_busy() => return Err(busy()),
            // Nobody has to wait for this either.
            false => {
                let asked = self.state(scope, id)?.asked;
                let year = gather(scope, &asked);
                // First, as another account learns nothing of how it went.
                self.is_still_open(from, scope, id)?;
                Some(self.told_now(from, &review, &year?)?)
            }
        };
        change(told)?.ok_or_else(|| failed(NotTold.into()))
    }

    /// Reads in the photo a change puts into the book, if it is a new one.
    pub(super) fn new_photo(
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
        let found = from.photos.found(from.app, owner, photo, from.zone);
        // It may say so in another way.
        if from.scope() != scope {
            return Err(account_changed());
        }
        let found = found?;
        let copy = |found: &FoundPhoto| self.store.new_photo(review.id, found);
        NO_PHOTO.read_in(found, copy).map(Some)
    }

    /// What a book is told from that nobody kept it for, by its year as it is now. What is
    /// not there any more is missing. `review_values_away` while the values of its tours are
    /// being made, and not whole while anything else of it is away.
    pub(super) fn told_now(
        &self,
        from: &Sources,
        review: &Review,
        year: &Gathered,
    ) -> CommandResult<ToldAnew> {
        let list = self.store.outline(review.id).map_err(failed)?;
        for id in recordings_away(&list.outline, &year.input) {
            if from.app.has_values_coming(id)? {
                let message = "its tours have no values yet";
                return Err(CommandError::new("review_values_away", message));
            }
        }
        let anew = told_anew(review, &list.outline, &year.input, year.maps.ground());
        Ok(ToldAnew {
            is_whole: anew.is_whole && year.maps.are_read(),
            ..anew
        })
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
