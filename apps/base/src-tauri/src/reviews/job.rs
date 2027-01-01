//! The work of making the book of a review, from gathering what there is now to the stored
//! book. It knows nothing of the window, as that of a calendar: whoever runs it is told
//! how far it is, and the store what became of it. Nothing it tells names a person, a day
//! or a file.

use std::sync::atomic::{AtomicBool, Ordering};

use core_book::review::{
    Review, ReviewAgain, ReviewAsked, ReviewDone, ReviewHelpers, ReviewPage, ReviewRun,
    ReviewStage, ReviewTold, ReviewWriters, Reviews as Store, StoredOutline, produce_review,
};
use core_book::{BookError, OnGone, Progress, StoreError, Why};
use core_storage::Scope;
use uuid::Uuid;

use super::Reviews;
use super::gathered::{Gathered, Sources};
use super::list::renew_list;
use crate::book_models::{self, ModelSettings, ReviewModels};
use crate::making::{Halted, NOT_WRITTEN, PAGES, PHOTOS, STOPPED, name_of};

const NOTHING: &str = "Für einen Rückblick ist nichts mehr da.";
const NOT_READ: &str = "Die Touren und Fotos lassen sich nicht lesen.";
const RENEWED: &str = "Touren oder Fotos haben sich geändert, seit die Liste zusammengestellt \
                       wurde. Der Rückblick ist aus dem gemacht, was jetzt da ist.";
/// One run for a review that is not finished.
pub struct Work<'a> {
    pub reviews: &'a Reviews,
    pub from: Sources<'a>,
    pub review: Uuid,
    pub stop: &'a AtomicBool,
    /// `None`: without a model; what it did before stays.
    pub models: Option<&'a ModelSettings>,
    /// Hears the stage and how many of all are done; of 0 it is not known yet.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

fn not_stored(error: StoreError) -> Halted {
    Halted::failed(match error {
        StoreError::Damaged => "Der Rückblick ist beschädigt.",
        StoreError::Newer => "Der Rückblick ist von einer neueren Version von Base.",
        // Nobody reads it: there is no review any more.
        StoreError::Gone => "Der Rückblick ist gelöscht.",
        StoreError::Finished => "Der Rückblick ist schon fertig.",
        StoreError::Book(error) => return error.into(),
        StoreError::Io(why) => {
            eprintln!("error: a review cannot be stored: {why}");
            NOT_WRITTEN
        }
        // Those of books, of calendars and of copying.
        _ => NOT_WRITTEN,
    })
}

/// Goes on with the review until it is finished or something halts it, and stores which
/// of the two; what cannot be stored is kept as long as Base runs.
pub fn run(work: &Work) {
    let Err(halted) = make(work) else {
        return;
    };
    let (progress, remarks) = halted.told(work.is_stopped());
    let stage = ReviewStage::Book(progress);
    let has_book = work.store().review(work.review).is_ok();
    // One with a book only needs to be noted as finished, with the remarks that are there.
    if !has_book {
        let noted = work.store().set_stage(work.review, stage, remarks.clone());
        match noted {
            // Or it was deleted meanwhile.
            Ok(()) | Err(StoreError::Gone) => return,
            Err(e) => eprintln!("error: cannot store why a review is not finished: {e}"),
        }
    }
    // Who stopped it knows.
    if progress != Progress::Unfinished(Why::Stopped) {
        work.reviews
            .unstored()
            .insert(work.review, (stage, remarks));
    }
}

impl Work<'_> {
    fn store(&self) -> &Store {
        &self.reviews.store
    }

    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn go_on(&self) -> Result<(), Halted> {
        match self.is_stopped() {
            true => Err(STOPPED),
            false => Ok(()),
        }
    }

    /// Unfinished as long as it is not finished; the remarks are kept for the end.
    fn note(&self, remarks: Vec<String>) -> Result<(), Halted> {
        let stage = ReviewStage::Book(Progress::Unfinished(Why::Stopped));
        let noted = self.store().set_stage(self.review, stage, remarks);
        noted.map_err(not_stored)
    }

    /// Everything as it is now, whatever the list was made from.
    fn gather(&self, owner: Option<Uuid>, asked: &ReviewAsked) -> Result<Gathered, Halted> {
        let scope = owner.map_or(Scope::Unowned, Scope::Owner);
        let gathered = self.from.gather(scope, asked, &self.reviews.data_dir);
        // Before another account is opened the run is stopped.
        self.go_on()?;
        gathered.map_err(|e| {
            eprintln!("error: a review cannot be gathered: {}", e.code);
            Halted::failed(NOT_READ)
        })
    }
}

fn make(work: &Work) -> Result<(), Halted> {
    let (store, id) = (work.store(), work.review);
    let state = store.state(id).map_err(not_stored)?;
    let (asked, mut done) = match store.begin_again(id) {
        Ok(ReviewAgain::GoOn(asked, done)) => (asked, done),
        // The program ended just before it could note that.
        Ok(ReviewAgain::Made(review)) => return finish(work, &review, state.remarks),
        Err(StoreError::Finished) => return Ok(()),
        Err(error) => return Err(not_stored(error)),
    };
    // What an earlier run said does not count any more.
    work.note(Vec::new())?;
    (work.tell)(PHOTOS, 0, 0);
    // So a change that was allowed just before this began is waited for.
    let stored = store.change_outline(id, |list| Ok(list.clone()));
    let mut list = stored.map_err(not_stored)?;
    let gathered = work.gather(state.owner, &asked)?;
    let is_other = list.made_from != gathered.made_from;
    if is_other {
        renew_list(&mut list, &gathered, &asked);
    }

    let models = work.models.map(book_models::of_review).transpose();
    let models = models.map_err(Halted::gone)?;
    work.go_on()?;
    let made = produced(work, &asked, &list, &gathered, models.as_ref(), &mut done)?;
    let (review, told, mut remarks) = made;
    remarks.extend(nothing_judged(&review, &done));
    if is_other {
        remarks.insert(0, RENEWED.to_owned());
    }
    remarks.extend(gathered.problems());
    remarks.extend(models.into_iter().flat_map(|models| models.remarks));
    if is_empty(&review) {
        remarks.insert(0, NOTHING.to_owned());
        return Err(Halted {
            why: Why::Failed,
            remarks,
        });
    }
    // Before the book is there: should the program end in between, the next run only
    // finishes it, and has them from here.
    work.note(remarks.clone())?;
    (work.tell)(PAGES, 0, 1);
    // The list only with the book: until then the user finds it as they left it, and the
    // next run sees that it is another.
    match store.finish_with(id, &review, Some(&told), is_other.then_some(list), remarks) {
        Ok(()) | Err(StoreError::Finished) => {}
        Err(error) => return Err(not_stored(error)),
    }
    (work.tell)(PAGES, 1, 1);
    Ok(())
}

fn produced(
    work: &Work,
    asked: &ReviewAsked,
    list: &StoredOutline,
    gathered: &Gathered,
    models: Option<&ReviewModels>,
    done: &mut ReviewDone,
) -> Result<(Review, ReviewTold, Vec<String>), Halted> {
    let texts = models.and_then(|models| models.texts.as_ref());
    let helpers = ReviewHelpers {
        judge: models.map(|models| &*models.judge),
        writers: ReviewWriters {
            writer: texts.map(|(writer, _)| &**writer),
            prover: texts.map(|(_, prover)| &**prover),
        },
    };
    let store = work.store();
    let run = ReviewRun {
        progress: &|stage, n, all| (work.tell)(name_of(stage), n, all),
        keep: &|done| {
            let kept = store.keep(work.review, done);
            kept.map_err(|e| BookError::Io(e.to_string()))
        },
        stop: work.stop,
        on_gone: OnGone::Stop,
    };
    let made = produce_review(
        &asked.order,
        &list.outline,
        &gathered.input,
        gathered.maps.ground(),
        &store.folder(work.review),
        &helpers,
        done,
        &run,
    );
    Ok(made?)
}

/// If no photo is left and the model is why, which the core tells only of single ones.
fn nothing_judged(review: &Review, done: &ReviewDone) -> Option<String> {
    let mut marks = done.photos.marks.values();
    if !review.photos.is_empty() || !marks.clone().any(Option::is_none) {
        return None;
    }
    let told = match marks.all(Option::is_none) {
        true => "Das Modell hat zu keinem der Fotos eine brauchbare Antwort gegeben.",
        false => "Kein Foto ist übrig. Zu einigen hat das Modell keine brauchbare Antwort gegeben.",
    };
    Some(told.to_owned())
}

/// Whether nothing is on its pages but the cover and the map.
fn is_empty(review: &Review) -> bool {
    let pages = review.pages();
    let mut pages = pages.iter();
    pages.all(|page| matches!(page, ReviewPage::Cover | ReviewPage::Map))
}

/// One that is finished already is what was wanted.
fn finish(work: &Work, review: &Review, remarks: Vec<String>) -> Result<(), Halted> {
    match work.store().finish(work.review, review, remarks) {
        Ok(()) | Err(StoreError::Finished) => Ok(()),
        Err(error) => Err(not_stored(error)),
    }
}

#[cfg(test)]
mod tests;
