//! Reviews of a year. Each belongs to the account it was made in and goes with it.
//!
//! First there is only a list of chapters, which the user changes, see [`list`]; what it
//! was gathered from stays in memory while it is open, see [`gathered`]. The book is made
//! from it in the background, see [`job`], and nothing else is made meanwhile, see
//! [`Making`]. Once it is there it can be changed, see [`change`]. Whatever is asked for is
//! only given to its account.

mod accounts;
mod candidates;
mod change;
pub mod commands;
mod forms;
mod gathered;
mod job;
mod list;
pub mod pages;
mod pdf;
mod rewrite;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_book::review::{
    Outline, OutlineEditError, Review, ReviewAsked, ReviewDone, ReviewEntry, ReviewKind,
    ReviewStage, ReviewState, Reviews as Store,
};
use core_book::{Progress, StoreError};
use core_storage::Scope;
use time::Date;
use uuid::Uuid;

use self::forms::{EntryForm, ReviewsOverview, RunningReview};
use self::gathered::{Kept, Sources};
use self::rewrite::Writing;
use crate::books::owner_of;
use crate::calendars::cover_text;
use crate::error::{CommandError, CommandResult};
use crate::library::notes::Notes;
use crate::making::{FreeSpace, Making, Step, What, busy, copied, is_short_of_room};
use crate::page_pictures::Pages;

const PENDING: &str = "reviews-pending.json";
const TOO_LONG: &str = "review_too_long";
/// Where the store keeps what a run has done.
const DONE: &str = "done.json";

const UNTICKED: &str = "In der Liste ist nichts angehakt.";
const MARKS_LOST: &str = "Die Bewertungen der Fotos ließen sich nicht lesen. Beim nächsten \
                          Erstellen werden die Fotos neu bewertet.";

/// Managed state: the stored reviews, the one that is being made, and what the open list
/// was gathered from.
pub struct Reviews {
    store: Store,
    notes: Notes,
    data_dir: PathBuf,
    /// The place it shares with the books and calendars.
    making: Arc<Making>,
    gathered: Kept,
    /// Held while what a book is told from is gathered for its first change.
    telling: Mutex<()>,
    /// The text of a chapter that is being written anew.
    writing: Writing,
    pages: Pages,
    /// Why the last runs of these ended, if that could not be stored: told until the next
    /// one, or until Base ends.
    unstored: Mutex<HashMap<Uuid, (ReviewStage, Vec<String>)>>,
}

/// A review whose book counts as being made until [`Reviews::end`].
#[derive(Debug)]
pub struct Started {
    pub review: Uuid,
    pub owner: Option<Uuid>,
    pub stop: Arc<AtomicBool>,
}

fn not_found() -> CommandError {
    CommandError::new("not_found", "there is no such review")
}

fn account_changed() -> CommandError {
    CommandError::new("account_changed", "another account is open")
}

/// With codes and words for a review, which name nothing of it.
fn failed(error: StoreError) -> CommandError {
    let (code, message) = match error {
        StoreError::Gone => return not_found(),
        StoreError::Damaged => ("review_damaged", "the review is damaged"),
        StoreError::Newer => ("review_newer", "the review is of a newer version"),
        StoreError::Finished => ("review_finished", "the review is finished"),
        StoreError::NoSpace => return no_space(),
        StoreError::Book(_) => return pages_failed(),
        error => return error.into(),
    };
    CommandError::new(code, message)
}

/// Without why: that would name the page and what is on it.
fn pages_failed() -> CommandError {
    CommandError::new("review_pages", "the pages cannot be made")
}

/// `reasons`: what may be why, in German for the user.
fn nothing(reasons: Vec<String>) -> CommandError {
    CommandError {
        reasons,
        ..CommandError::new("review_nothing", "there is nothing for a review")
    }
}

/// Whether nothing with a tick would have a page.
fn is_unticked(outline: &Outline, kind: ReviewKind) -> bool {
    let mut chapters = outline.chapters.iter().filter(|chapter| chapter.ticked);
    let has_chapter = chapters.any(|chapter| chapter.days.iter().any(|day| day.ticked));
    let has_bars = outline.between_ticked && !outline.between.is_empty();
    !has_chapter && !(has_bars && kind != ReviewKind::Family)
}

fn no_space() -> CommandError {
    let message = "there is not enough free space for a review";
    CommandError::new("review_no_space", message)
}

/// Why a list stayed as it was.
fn refused(why: OutlineEditError) -> CommandError {
    let (code, most) = match why {
        OutlineEditError::NotHere => ("review_not_here", None),
        OutlineEditError::Recorded => ("review_recorded", None),
        OutlineEditError::TooLong { most } => (TOO_LONG, Some(most)),
        OutlineEditError::OnlyDay => ("review_only_day", None),
        OutlineEditError::Month => ("review_month", None),
    };
    CommandError {
        most,
        ..CommandError::new(code, why.to_string())
    }
}

/// As the form gives it, if a review can be made of it: of days in their order, twelve
/// months at most.
fn checked(mut asked: ReviewAsked) -> CommandResult<ReviewAsked> {
    let order = &mut asked.order;
    let is_year = |day: Date| (1900..=2100).contains(&day.year());
    if !is_year(order.from) || !is_year(order.to) {
        return Err(CommandError::new("invalid", "no review is of such a year"));
    }
    if order.from > order.to || order.to >= in_a_year(order.from) {
        let message = "a review is of twelve months at most";
        return Err(CommandError::new("review_period", message));
    }
    for text in [&mut order.title, &mut order.below] {
        *text = cover_text(text, TOO_LONG)?;
    }
    Ok(asked)
}

/// The same day of the next year; for 29 February the day after its end.
fn in_a_year(day: Date) -> Date {
    let next = day.replace_year(day.year() + 1);
    next.unwrap_or(day + time::Duration::days(366))
}

impl Reviews {
    pub fn new(data_dir: &Path, making: Arc<Making>) -> Reviews {
        Reviews {
            store: Store::at(data_dir),
            notes: Notes::at(data_dir, PENDING),
            data_dir: data_dir.to_owned(),
            making,
            gathered: Kept::default(),
            telling: Mutex::default(),
            writing: Writing::default(),
            pages: Pages::default(),
            unstored: Mutex::default(),
        }
    }

    fn unstored(&self) -> MutexGuard<'_, HashMap<Uuid, (ReviewStage, Vec<String>)>> {
        self.unstored.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// As its last run left it, also where that could not be stored.
    fn as_it_ended(&self, id: Uuid, mut state: ReviewState) -> ReviewState {
        if let Some((stage, remarks)) = self.unstored().get(&id) {
            state.stage = *stage;
            state.remarks.clone_from(remarks);
        }
        state
    }

    /// How many go with an account; none while nobody is signed in. Those that cannot be
    /// read do not count: nobody knows whose they are.
    pub fn count(&self, scope: Scope) -> usize {
        let Ok(owner) = owner_of(scope) else {
            return 0;
        };
        let reviews = self.store.list(owner);
        reviews.iter().filter(|entry| entry.state.is_some()).count()
    }

    /// From now on the book of this one is being made, or goes on.
    fn begin(&self, scope: Scope, id: Uuid, free_space: FreeSpace) -> CommandResult<Started> {
        let state = self.state(scope, id)?;
        if state.stage == ReviewStage::Book(Progress::Finished) {
            return Err(failed(StoreError::Finished));
        }
        let free = self.making.free()?;
        match self.store.review(id) {
            // It only needs to be noted as finished.
            Ok(_) => {}
            Err(StoreError::Gone) => {
                let list = self.store.outline(id).map_err(failed)?;
                if is_unticked(&list.outline, state.asked.order.kind) {
                    return Err(nothing(vec![UNTICKED.to_owned()]));
                }
                let has = copied(&self.store.folder(id));
                if is_short_of_room(&self.data_dir, has, free_space) {
                    return Err(no_space());
                }
            }
            Err(error) => return Err(failed(error)),
        }
        // The run gathers for itself.
        self.gathered.forget_one(id);
        self.unstored().remove(&id);
        let stop = free.begin(What::Review, id, state.owner);
        Ok(Started {
            review: id,
            owner: state.owner,
            stop,
        })
    }

    /// The thread of the review is over.
    fn end(&self) {
        self.making.end();
    }

    fn cancel(&self, scope: Scope) -> CommandResult<()> {
        self.making.cancel(What::Review, owner_of(scope)?);
        Ok(())
    }

    /// Notes how far the review is; returns that to be told.
    fn progress(&self, stage: &'static str, done: usize, total: usize) -> Option<RunningReview> {
        let step = Step { stage, done, total };
        Some((self.making.note(step)?, step).into())
    }

    /// The book of the open account.
    fn review(&self, scope: Scope, id: Uuid) -> CommandResult<Review> {
        self.state(scope, id)?;
        self.store.review(id).map_err(failed)
    }

    /// What the core told of it, the reason why it waits first. Unlike opening it this
    /// gathers nothing.
    fn remarks(&self, scope: Scope, id: Uuid) -> CommandResult<Vec<String>> {
        Ok(self.state(scope, id)?.remarks)
    }

    /// A new draft with the list of a finished one, which stays as it is. Its photos need
    /// not be judged again.
    fn change_list(&self, scope: Scope, id: Uuid, free_space: FreeSpace) -> CommandResult<Uuid> {
        let review = self.review(scope, id)?;
        // If nobody knows, the disk will say so.
        let has_room = |bytes| free_space(&self.data_dir).map_or(true, |free| free > bytes);
        let done = std::fs::read(self.store.folder(id).join(DONE)).unwrap_or_default();
        let is_lost = serde_json::from_slice::<ReviewDone>(&done).is_err();
        let draft = self.store.draft_of(id, &has_room).map_err(failed)?;
        if is_lost && !review.photos.is_empty() {
            let told = vec![MARKS_LOST.to_owned()];
            let noted = self.store.set_stage(draft, ReviewStage::Draft, told);
            noted.map_err(failed)?;
        }
        Ok(draft)
    }

    fn delete(&self, scope: Scope, id: Uuid) -> CommandResult<()> {
        // Finds also one whose state cannot be read.
        let entry = self.store.entry(id, owner_of(scope)?);
        entry.ok_or_else(not_found)?;
        if self.making.is_making(id) {
            return Err(busy());
        }
        self.gathered.forget_one(id);
        self.store.delete(id).map_err(failed)?;
        self.unstored().remove(&id);
        Ok(())
    }

    /// Another account is open: nothing of the last one stays in memory, and no text is
    /// written for it any more.
    pub fn forget_gathered(&self) {
        self.writing.stop();
        self.gathered.forget();
    }

    fn overview(&self, scope: Scope) -> ReviewsOverview {
        let Ok(owner) = owner_of(scope) else {
            return ReviewsOverview::default();
        };
        let running = self.making.of(What::Review, owner);
        let reviews = self.store.list(owner).into_iter();
        ReviewsOverview {
            reviews: reviews.map(|entry| self.entry_form(entry)).collect(),
            running: running.map(Into::into),
        }
    }

    fn entry_form(&self, mut entry: ReviewEntry) -> EntryForm {
        let state = entry.state.take();
        entry.state = state.map(|state| self.as_it_ended(entry.id, state));
        entry.into()
    }

    /// After what took long: whether the account that asked is still open, and the review is
    /// there.
    fn is_still_open(&self, from: &Sources, scope: Scope, id: Uuid) -> CommandResult<()> {
        if from.scope() != scope {
            return Err(account_changed());
        }
        self.state(scope, id).map(|_| ())
    }

    fn state(&self, scope: Scope, review: Uuid) -> CommandResult<ReviewState> {
        let owner = owner_of(scope)?;
        let state = self.store.state(review).map_err(failed)?;
        match state.owner == owner {
            true => Ok(self.as_it_ended(review, state)),
            false => Err(not_found()),
        }
    }
}
