//! Another text for a chapter of a finished review. It is only proposed: the page shows it,
//! and the user takes it over as any other text, see [`change`](super::change).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_book::Halt;
use core_book::review::{
    ChapterTold, Review, ReviewAsked, ReviewEditError, ReviewWriters, Rewriting, names_near_home,
    rewrite_chapter,
};
use core_storage::Scope;
use serde::Serialize;
use uuid::Uuid;

use super::gathered::{Gathered, Gathering, Sources};
use super::{Reviews, failed};
use crate::book_models::review_writers;
use crate::books::{Alone, Books, owner_of};
use crate::error::{CommandError, CommandResult};

/// Another text for a chapter. Without `Debug`: it is private.
#[derive(Serialize)]
pub struct Rewritten {
    /// `None`: the models had none that is good enough, or there is nothing to write from.
    pub text: Option<String>,
    /// Nobody knows the names of the places near home, as the maps cannot be read or have
    /// none there: one may be in the text, which the user is to be told.
    pub home_unchecked: bool,
}

/// The text that is being written, if there is one.
#[derive(Default)]
pub(super) struct Writing(Mutex<Option<Running>>);

struct Running {
    owner: Option<Uuid>,
    stop: Arc<AtomicBool>,
}

/// While it lives, a text is being written and can be stopped.
struct Turn<'a> {
    writing: &'a Writing,
    stop: Arc<AtomicBool>,
    /// Goes last: nobody else begins before this one is over.
    _alone: Alone<'a>,
}

impl Writing {
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin<'a>(&'a self, owner: Option<Uuid>, alone: Alone<'a>) -> Turn<'a> {
        let stop = Arc::new(AtomicBool::new(false));
        *self.running() = Some(Running {
            owner,
            stop: Arc::clone(&stop),
        });
        Turn {
            writing: self,
            stop,
            _alone: alone,
        }
    }

    /// Whosever it is; does not wait.
    pub(super) fn stop(&self) {
        self.stop_if(|_| true);
    }

    fn stop_if(&self, is_meant: impl Fn(&Running) -> bool) {
        let running = self.running();
        if let Some(running) = running.as_ref().filter(|running| is_meant(running)) {
            running.stop.store(true, Ordering::SeqCst);
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.writing.running() = None;
    }
}

impl Reviews {
    /// Another text from the models for a chapter, which counts from 0; stores nothing, and
    /// the book can be changed meanwhile. `wish`: what the user wants of it. One text at a
    /// time, whether of a book or of a review, and not while something is being made.
    pub(super) fn rewrite(
        &self,
        from: &Sources,
        books: &Books,
        id: Uuid,
        chapter: usize,
        wish: Option<&str>,
    ) -> CommandResult<Rewritten> {
        let gather = |scope, asked: &ReviewAsked| from.gather(scope, asked, &self.data_dir);
        self.rewrite_from((from, &gather), books, id, chapter, wish)
    }

    /// With what gathers the year, for tests.
    pub(super) fn rewrite_from(
        &self,
        (from, gather): (&Sources, &Gathering),
        books: &Books,
        id: Uuid,
        chapter: usize,
        wish: Option<&str>,
    ) -> CommandResult<Rewritten> {
        let scope = from.scope();
        let review = self.changeable_book(scope, id)?;
        let Some(of) = review.chapters.get(chapter) else {
            return Err(failed(ReviewEditError::NotHere.into()));
        };
        if of.month {
            let message = "a month has no text of its own";
            return Err(CommandError::new("review_no_text", message));
        }
        let turn = self.writing.begin(owner_of(scope)?, books.writing(wish)?);
        // Who changed the account before that could not stop it.
        self.is_still_open(from, scope, id)?;
        let (writer, prover) = review_writers(&books.settings())
            .map_err(|code| CommandError::new(code, "no model can write"))?;
        let asked = self.state(scope, id)?.asked;
        let source = gather(scope, &asked);
        // First, as another account learns nothing of how it went.
        self.is_still_open(from, scope, id)?;
        let source = source?;
        let (told, near_home) = self.source_of(from, &review, chapter, &source)?;
        let of = Rewriting {
            told: &told,
            title: of.shown_title(),
            now: of.shown_text(),
            own: of.own_text.is_some(),
            wish,
            near_home: &near_home,
        };
        let writers = ReviewWriters {
            writer: Some(&*writer),
            prover: Some(&*prover),
        };
        let text = rewrite_chapter(&of, &writers, &turn.stop);
        self.is_still_open(from, scope, id)?;
        let text = text.map_err(|halt| match halt {
            Halt::Stopped => CommandError::new("review_rewrite_stopped", "the writing was stopped"),
            Halt::Gone => CommandError::new("model_gone", "the model does not answer any more"),
            Halt::Failed(error) => failed(error.into()),
        })?;
        Ok(Rewritten {
            text,
            home_unchecked: near_home.is_empty() || !source.maps.are_read(),
        })
    }

    /// What a chapter is told from, and the names near home. Where that is nobody stored, so
    /// they are reckoned each time and go nowhere else.
    fn source_of(
        &self,
        from: &Sources,
        review: &Review,
        chapter: usize,
        gathered: &Gathered,
    ) -> CommandResult<(ChapterTold, Vec<String>)> {
        let (input, ground) = (&gathered.input, gathered.maps.ground());
        let told = match self.store.told(review.id).map_err(failed)? {
            Some(told) => told,
            None => self.told_now(from, review, gathered)?.told,
        };
        let told = told.chapters.into_iter().nth(chapter);
        Ok((told.unwrap_or_default(), names_near_home(input, ground)))
    }

    /// Ends the writing of a text, if it is for this account: with the next request to a
    /// model, so the one that runs is still waited for.
    pub(super) fn stop_rewriting(&self, scope: Scope) -> CommandResult<()> {
        let owner = owner_of(scope)?;
        self.writing.stop_if(|running| running.owner == owner);
        Ok(())
    }
}
