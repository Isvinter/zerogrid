//! The list of a review: gathered, opened, changed and made anew.

use std::sync::Arc;

use core_book::review::{
    At, Outline, OutlineEdit, OutlineEditError, ReviewAsked, StoredOutline, apply_outline, outline,
    renewed,
};
use core_book::{StoreError, Unread};
use core_storage::Scope;
use uuid::Uuid;

use super::forms::{self, DayPhoto, OpenReview};
use super::gathered::{Gathered, Sources};
use super::{Reviews, account_changed, checked, failed, not_found, nothing, refused};
use crate::books::owner_of;
use crate::error::CommandResult;
use crate::making::busy;

/// Of an outline that was just made.
fn is_empty(outline: &Outline) -> bool {
    outline.chapters.is_empty() && outline.between.is_empty() && outline.loose.is_empty()
}

impl Reviews {
    /// Gathers everything of the period and stores its list as a draft. An empty one is
    /// refused with `review_nothing`, and nothing is stored.
    pub(super) fn compose(&self, from: &Sources, asked: ReviewAsked) -> CommandResult<Uuid> {
        self.compose_while(from, asked, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn compose_while(
        &self,
        from: &Sources,
        asked: ReviewAsked,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Uuid> {
        let scope = from.scope();
        let owner = owner_of(scope)?;
        let asked = checked(asked)?;
        let gathered = from.gather(scope, &asked, &self.data_dir)?;
        let outline = outline(&gathered.input, &asked.order);
        if is_empty(&outline) {
            return Err(nothing([outline.hints, gathered.problems()].concat()));
        }
        meanwhile();
        let _job = from.accounts.job();
        if from.scope() != scope {
            return Err(account_changed());
        }
        let list = StoredOutline {
            outline,
            made_from: gathered.made_from,
        };
        let id = self.store.create(owner, &asked, &list).map_err(failed)?;
        self.gathered.put(id, gathered);
        Ok(id)
    }

    /// With its list, as long as there is no book; gathered again only if something changed
    /// since. While the book is being made there is neither.
    pub(super) fn open(&self, from: &Sources, id: Uuid) -> CommandResult<OpenReview> {
        self.open_while(from, id, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn open_while(
        &self,
        from: &Sources,
        id: Uuid,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<OpenReview> {
        let scope = from.scope();
        let open = self.open_of(scope, id)?;
        if open.made.is_some() || self.making.is_making(id) {
            return Ok(open);
        }
        let gathered = match self.gathered.as_now(from, scope, id)? {
            Some(kept) => kept,
            None => self.gather_anew(from, scope, id, &open.asked, meanwhile)?,
        };
        let open = self.with_list(scope, id, &open.asked, &gathered)?;
        // Another account may have been opened meanwhile.
        match from.scope() == scope {
            true => Ok(open),
            false => Err(account_changed()),
        }
    }

    fn gather_anew(
        &self,
        from: &Sources,
        scope: Scope,
        id: Uuid,
        asked: &ReviewAsked,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Arc<Gathered>> {
        let gathered = from.gather(scope, asked, &self.data_dir)?;
        meanwhile();
        let _job = from.accounts.job();
        match from.scope() == scope {
            true => Ok(self.gathered.put(id, gathered)),
            false => Err(account_changed()),
        }
    }

    /// All but the list.
    pub(super) fn open_of(&self, scope: Scope, id: Uuid) -> CommandResult<OpenReview> {
        let entry = self.store.entry(id, owner_of(scope)?);
        let entry = entry.ok_or_else(not_found)?;
        // Tells also what is wrong with one that cannot be read.
        let state = self.store.state(id).map_err(failed)?;
        let state = self.as_it_ended(id, state);
        let (made, undo) = match (self.store.review(id), entry.unread) {
            (Err(StoreError::Gone), None) => (None, false),
            // The list cannot be read, or the book is missing.
            (Err(StoreError::Gone), Some(Unread::Newer)) => return Err(failed(StoreError::Newer)),
            (Err(StoreError::Gone), Some(_)) => return Err(failed(StoreError::Damaged)),
            (review, _) => {
                let (made, undo) = self.book_form(&review.map_err(failed)?);
                (Some(made), undo)
            }
        };
        Ok(OpenReview {
            entry: self.entry_form(entry),
            asked: state.asked,
            remarks: state.remarks,
            list: None,
            undo,
            made,
        })
    }

    /// As it is now, with its list, unless a run began meanwhile: then as while it is being
    /// made, or with its book.
    fn with_list(
        &self,
        scope: Scope,
        id: Uuid,
        asked: &ReviewAsked,
        gathered: &Gathered,
    ) -> CommandResult<OpenReview> {
        let stored = self.store.outline(id).map_err(failed)?;
        let list = forms::list(stored, gathered, &asked.order);
        // First, for a run that ends in between has stored its book by then.
        let is_making = self.making.is_making(id);
        let open = self.open_of(scope, id)?;
        if is_making || open.made.is_some() {
            // It may have come into memory after the run let go of it.
            self.gathered.forget_one(id);
            return Ok(open);
        }
        Ok(OpenReview {
            list: Some(list),
            ..open
        })
    }

    /// The photos of a row that are there, as many as the list says.
    pub(super) fn day_photos(
        &self,
        from: &Sources,
        id: Uuid,
        row: At,
    ) -> CommandResult<Vec<DayPhoto>> {
        self.day_photos_while(from, id, row, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn day_photos_while(
        &self,
        from: &Sources,
        id: Uuid,
        row: At,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Vec<DayPhoto>> {
        let scope = from.scope();
        let asked = self.changeable(scope, id)?;
        // That of the list in sight, whatever changed since.
        let gathered = match self.gathered.of(scope, id) {
            Some(kept) => kept,
            None => {
                let gathered = self.gather_anew(from, scope, id, &asked, meanwhile)?;
                // It may have come into memory after a run let go of it.
                let still = self.changeable(scope, id);
                still.inspect_err(|_| self.gathered.forget_one(id))?;
                gathered
            }
        };
        let list = self.store.outline(id).map_err(failed)?;
        let photos = forms::photos_at(row, &list.outline, &gathered.input);
        let photos = photos.ok_or_else(|| refused(OutlineEditError::NotHere))?;
        let owner = owner_of(scope)?;
        let shown = photos.into_iter().map(|photo| {
            let hit = from.photos.picture_of(from.app, owner, photo.offer.id)?;
            Ok(DayPhoto::of(photo, hit))
        });
        let shown = shown.collect::<CommandResult<_>>()?;
        match from.scope() == scope {
            true => Ok(shown),
            false => Err(account_changed()),
        }
    }

    /// Changes the list and gives the review back. A refused change changes nothing.
    pub(super) fn edit(
        &self,
        from: &Sources,
        id: Uuid,
        edit: OutlineEdit,
    ) -> CommandResult<OpenReview> {
        // A click need not wait for what changed since: that is told at the next opening.
        let kept = |scope| self.gathered.of(scope, id);
        self.change(from, id, kept, |list, gathered, _| {
            apply_outline(&mut list.outline, &gathered.input, edit).map_err(refused)
        })
    }

    /// Makes the list from what there is now, and puts the changes of the user on it again.
    pub(super) fn renew(&self, from: &Sources, id: Uuid) -> CommandResult<OpenReview> {
        let kept = |scope| self.gathered.as_now(from, scope, id).ok().flatten();
        self.change(from, id, kept, |list, gathered, asked| {
            renew_list(list, gathered, asked);
            Ok(())
        })
    }

    pub(super) fn change(
        &self,
        from: &Sources,
        id: Uuid,
        kept: impl FnOnce(Scope) -> Option<Arc<Gathered>>,
        change: impl FnOnce(&mut StoredOutline, &Gathered, &ReviewAsked) -> CommandResult<()>,
    ) -> CommandResult<OpenReview> {
        let scope = from.scope();
        let asked = self.changeable(scope, id)?;
        let gathered = match kept(scope) {
            Some(kept) => kept,
            None => self.gather_anew(from, scope, id, &asked, || {})?,
        };
        let _job = from.accounts.job();
        if from.scope() != scope {
            return Err(account_changed());
        }
        let changed = self.store.change_outline(id, |list| {
            // A run that begins reads the list after this, or this sees that it began.
            if self.making.is_making(id) {
                self.gathered.forget_one(id);
                return Ok(Err(busy()));
            }
            let mut next = list.clone();
            let changed = change(&mut next, &gathered, &asked);
            if changed.is_ok() {
                *list = next;
            }
            Ok(changed)
        });
        changed.map_err(failed)??;
        self.with_list(scope, id, &asked, &gathered)
    }

    /// What was asked for, of one whose list can be changed.
    fn changeable(&self, scope: Scope, id: Uuid) -> CommandResult<ReviewAsked> {
        let state = self.state(scope, id)?;
        if self.making.is_making(id) {
            return Err(busy());
        }
        match self.store.review(id) {
            Ok(_) => Err(failed(StoreError::Finished)),
            Err(StoreError::Gone) => Ok(state.asked),
            Err(error) => Err(failed(error)),
        }
    }
}

/// The changes of the user stay, as far as what they are of is still there.
pub(super) fn renew_list(list: &mut StoredOutline, gathered: &Gathered, asked: &ReviewAsked) {
    list.outline = renewed(&list.outline, &gathered.input, &asked.order);
    list.made_from = gathered.made_from;
}
