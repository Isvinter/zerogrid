//! What is known of a review: what was asked for, how far it is, and its row in the list.

use std::fmt;

use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::STATE_VERSION;
use crate::review::{OUTLINE_VERSION, Outline, Review, ReviewDone, ReviewKind, ReviewOrder};
use crate::store::{Progress, Unread, now_ms};

/// What the form asked for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAsked {
    pub order: ReviewOrder,
    /// What it is made from, beside the photos of these folders.
    pub tours: bool,
    pub flights: bool,
    /// `None`: all.
    pub folders: Option<Vec<Uuid>>,
}

/// Only how many folders.
impl fmt::Debug for ReviewAsked {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewAsked")
            .field("order", &self.order)
            .field("tours", &self.tours)
            .field("flights", &self.flights)
            .field("folders", &self.folders.as_ref().map(Vec::len))
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewStage {
    /// Only a list; nobody asked for the book yet.
    Draft,
    /// Until that is finished, the list can still be changed.
    Book(Progress),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewState {
    pub version: u32,
    /// `None`: made without an account.
    pub owner: Option<Uuid>,
    pub asked: ReviewAsked,
    pub created_ms: i64,
    pub stage: ReviewStage,
    /// What the user should know about how the book was made.
    pub remarks: Vec<String>,
}

impl ReviewState {
    /// Of a list that is new.
    pub(super) fn draft(owner: Option<Uuid>, asked: ReviewAsked) -> ReviewState {
        ReviewState {
            version: STATE_VERSION,
            owner,
            asked,
            created_ms: now_ms(),
            stage: ReviewStage::Draft,
            remarks: Vec::new(),
        }
    }
}

/// Only how many remarks: they may name files.
impl fmt::Debug for ReviewState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewState")
            .field("version", &self.version)
            .field("owner", &self.owner)
            .field("asked", &self.asked)
            .field("created_ms", &self.created_ms)
            .field("stage", &self.stage)
            .field("remarks", &self.remarks.len())
            .finish()
    }
}

/// The list, as the user last left it.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredOutline {
    pub outline: Outline,
    /// The [`fingerprint`](crate::review::fingerprint) of the input it was made of last.
    pub made_from: Uuid,
}

/// The same as a file, which begins with its version as all others do.
#[derive(Serialize, Deserialize)]
pub(super) struct OutlineFile {
    version: u32,
    made_from: Uuid,
    outline: Outline,
}

impl From<StoredOutline> for OutlineFile {
    fn from(StoredOutline { outline, made_from }: StoredOutline) -> Self {
        OutlineFile {
            version: OUTLINE_VERSION,
            made_from,
            outline,
        }
    }
}

impl From<OutlineFile> for StoredOutline {
    fn from(file: OutlineFile) -> Self {
        StoredOutline {
            outline: file.outline,
            made_from: file.made_from,
        }
    }
}

/// How a book that is not finished goes on, see [`Reviews::begin_again`](super::Reviews::begin_again).
#[derive(Debug, PartialEq)]
pub enum ReviewAgain {
    /// From what was kept; for a new one that is nothing.
    GoOn(ReviewAsked, Box<ReviewDone>),
    /// The book is there: the program ended within [`Reviews::finish`](super::Reviews::finish),
    /// which only has to be called again, with this one.
    Made(Box<Review>),
}

/// A review in the list.
#[derive(Clone, PartialEq)]
pub struct ReviewEntry {
    pub id: Uuid,
    /// `None`: it cannot be read, so nobody knows whose review it is.
    pub state: Option<ReviewState>,
    /// Why something of it cannot be read, if so.
    pub unread: Option<Unread>,
    /// That of the book, or what was asked for as long as there is none.
    pub title: String,
    /// The [`review_page_key`](crate::review::review_page_key) of its cover, once there is
    /// a book.
    pub cover: Option<String>,
    /// The first and the last day, and the kind; `None` if nobody knows.
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub kind: Option<ReviewKind>,
    /// With the cover; 0 if there is no book yet.
    pub pages: usize,
}

/// Without title and days, which are private.
impl fmt::Debug for ReviewEntry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewEntry")
            .field("id", &self.id)
            .field("state", &self.state)
            .field("unread", &self.unread)
            .field("cover", &self.cover)
            .field("kind", &self.kind)
            .field("pages", &self.pages)
            .finish_non_exhaustive()
    }
}
