//! Reviews of a year. Each belongs to the account it was made in and goes with it.
//!
//! First there is only a list of chapters, which the user changes, see [`list`]; what it
//! was gathered from stays in memory while it is open, see [`gathered`]. Whatever is asked
//! for is only given to its account.

pub mod commands;
mod forms;
mod gathered;
mod list;
#[cfg(test)]
pub(crate) mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_book::StoreError;
use core_book::review::{OutlineEditError, ReviewAsked, ReviewState, Reviews as Store};
use core_storage::Scope;
use time::Date;
use uuid::Uuid;

use self::forms::ReviewsOverview;
use self::gathered::Kept;
use crate::books::owner_of;
use crate::calendars::cover_text;
use crate::error::{CommandError, CommandResult};
use crate::making::{Making, What};

const TOO_LONG: &str = "review_too_long";

/// Managed state: the stored reviews, and what the open list was gathered from.
pub struct Reviews {
    store: Store,
    data_dir: PathBuf,
    /// The place it shares with the books and calendars.
    making: Arc<Making>,
    gathered: Kept,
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
        StoreError::Book(_) => ("review_pages", "the pages cannot be made"),
        error => return error.into(),
    };
    CommandError::new(code, message)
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
            data_dir: data_dir.to_owned(),
            making,
            gathered: Kept::default(),
        }
    }

    /// Another account is open: nothing of the last one stays in memory.
    pub fn forget_gathered(&self) {
        self.gathered.forget();
    }

    fn overview(&self, scope: Scope) -> ReviewsOverview {
        let Ok(owner) = owner_of(scope) else {
            return ReviewsOverview::default();
        };
        let running = self.making.of(What::Review, owner);
        let reviews = self.store.list(owner);
        ReviewsOverview {
            reviews: reviews.into_iter().map(Into::into).collect(),
            running: running.map(Into::into),
        }
    }

    fn state(&self, scope: Scope, review: Uuid) -> CommandResult<ReviewState> {
        let owner = owner_of(scope)?;
        let state = self.store.state(review).map_err(failed)?;
        match state.owner == owner {
            true => Ok(state),
            false => Err(not_found()),
        }
    }
}
