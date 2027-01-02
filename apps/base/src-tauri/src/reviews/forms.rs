//! The reviews as the page has them. Days are "2027-08-03" where the page needs them, and
//! are told in words where it shows them.

mod list;
mod pages;
mod photos;
mod sources;

use std::fmt;

use core_book::review::{ReviewAsked, ReviewEntry, ReviewKind, ReviewStage};
use serde::Serialize;
use time::Date;
use uuid::Uuid;

#[cfg(test)]
pub(super) use self::list::DayForm;
pub(super) use self::list::{ListForm, list};
pub(super) use self::pages::{Made, made};
pub use self::photos::DayPhoto;
pub(super) use self::photos::photos_at;
pub use self::sources::ReviewForm;
use crate::making::{Step, code_of, code_of_unread};

/// How far the review is that is being made.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunningReview {
    pub(super) review: Uuid,
    #[serde(flatten)]
    pub(super) step: Step,
}

impl From<(Uuid, Step)> for RunningReview {
    fn from((review, step): (Uuid, Step)) -> Self {
        RunningReview { review, step }
    }
}

/// A review in the list.
#[derive(PartialEq, Serialize)]
pub struct EntryForm {
    pub(super) id: Uuid,
    pub(super) title: String,
    /// The first and the last day, and the kind; `None` if it cannot be read.
    pub(super) from: Option<Date>,
    pub(super) to: Option<Date>,
    pub(super) kind: Option<ReviewKind>,
    /// The key of the picture of its cover, once there is a book.
    pub(super) cover: Option<String>,
    /// With the cover; 0 without a book.
    pub(super) pages: usize,
    /// `draft`: nobody asked for the book yet; `finished`, or why it is not: `stopped`,
    /// `model_gone`, `failed`. `None`: nobody knows, and it can only be deleted.
    pub(super) stage: Option<&'static str>,
    pub(super) created_ms: Option<i64>,
    /// Why it cannot be read, if so: `damaged` or `newer`.
    pub(super) unread: Option<&'static str>,
}

/// Without title and days, which are private.
impl fmt::Debug for EntryForm {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("EntryForm")
            .field("id", &self.id)
            .field("stage", &self.stage)
            .field("unread", &self.unread)
            .finish_non_exhaustive()
    }
}

impl From<ReviewEntry> for EntryForm {
    fn from(entry: ReviewEntry) -> EntryForm {
        let state = entry.state.as_ref();
        EntryForm {
            id: entry.id,
            title: entry.title,
            from: entry.from,
            to: entry.to,
            kind: entry.kind,
            cover: entry.cover,
            pages: entry.pages,
            stage: state.map(|state| match state.stage {
                ReviewStage::Draft => "draft",
                ReviewStage::Book(progress) => code_of(progress),
            }),
            created_ms: state.map(|state| state.created_ms),
            unread: entry.unread.map(code_of_unread),
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct ReviewsOverview {
    pub(super) reviews: Vec<EntryForm>,
    pub(super) running: Option<RunningReview>,
}

#[derive(Serialize)]
pub struct OpenReview {
    pub(super) entry: EntryForm,
    /// What the form asked for, to begin a new one with.
    pub(super) asked: ReviewAsked,
    pub(super) remarks: Vec<String>,
    /// `None` once there is a book, and while it is being made.
    pub(super) list: Option<ListForm>,
    /// Whether a change of the book can be taken back.
    pub(super) undo: bool,
    /// `None` if there is no book.
    pub(super) made: Option<Made>,
}

/// Only which one it is: the rest is private.
impl fmt::Debug for OpenReview {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("OpenReview")
            .field("entry", &self.entry)
            .finish_non_exhaustive()
    }
}
