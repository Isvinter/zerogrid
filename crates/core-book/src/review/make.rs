//! Makes a review from its outline, so that it can be stopped at any time and go on
//! later from what is finished.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::taken::still_there;
use super::{
    ChapterTexts, Ground, Named, Outline, Review, ReviewInput, ReviewOrder, ReviewTold,
    ReviewWriters, choose_review_colours, entitled, map_page, name_places, taken, told_of,
    without_away,
};
use crate::BookError;
use crate::model::Judge;
use crate::work::{Done, Halt, OnGone, Stage, go_on};

mod filled;
mod photos;
mod told;

/// What is finished of a review. What is in here is not done again.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewDone {
    /// Its copies and marks; the texts of a book stay empty.
    pub photos: Done,
    pub texts: ChapterTexts,
    /// By the chapter, a key of what its text was told from: with another one it is
    /// written anew.
    #[serde(default)]
    pub facts: BTreeMap<Uuid, Uuid>,
}

/// How much there is of each; the texts are private.
impl fmt::Debug for ReviewDone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewDone")
            .field("measured", &self.photos.measured.len())
            .field("unreadable", &self.photos.unreadable.len())
            .field("marks", &self.photos.marks.len())
            .field("texts", &self.texts.len())
            .finish_non_exhaustive()
    }
}

/// As [`Run`](crate::Run).
pub struct ReviewRun<'a> {
    /// Hears how many of all are done, those from before included.
    pub progress: &'a (dyn Fn(Stage, usize, usize) + Sync),
    /// Called after each photo, mark and text and each sentence that was read, never
    /// twice at a time but from several threads. If it fails, the work stops.
    pub keep: &'a (dyn Fn(&ReviewDone) -> Result<(), BookError> + Sync),
    /// Read before each photo and each request to a model.
    pub stop: &'a AtomicBool,
    pub on_gone: OnGone,
}

/// The models; what nobody does stays plain, but what is done already counts.
pub struct ReviewHelpers<'a> {
    pub judge: Option<&'a dyn Judge>,
    /// No text is printed that no prover has read, so without one all are plain.
    pub writers: ReviewWriters<'a>,
}

/// Copies the photos worth a closer look into the folder `photos` of `dir`, has them
/// judged, spreads them over the pages, draws the map into `dir` and has the chapters
/// told. What `done` has already is not done again, and all that gets done is added to
/// it, so that after a [`Halt`] the same call goes on. The same `done` gives the same
/// review, down to the bytes of its PDF.
///
/// Only chapters and days with a tick are in it, and nothing of what is left out, taken out,
/// away for a while or not in `input` any more. A title of the user's own stays; all others
/// get the name of their places. The id of the review is nil: whoever stores it gives it
/// one. Also returns what is stored with it so that it can be changed, and what the user
/// should know of it, in German, without names and paths.
///
/// The folder `photos` must be there: that of a deleted review must not come back.
#[allow(clippy::too_many_arguments)]
pub fn produce_review(
    order: &ReviewOrder,
    outline: &Outline,
    input: &ReviewInput,
    ground: &dyn Ground,
    dir: &Path,
    helpers: &ReviewHelpers,
    done: &mut ReviewDone,
    run: &ReviewRun,
) -> Result<(Review, ReviewTold, Vec<String>), Halt> {
    go_on(run.stop)?;
    let Gathered {
        input,
        outline,
        named,
    } = &Gathered::from(outline, input, ground);
    let source = Source {
        order,
        outline,
        input,
        named,
        dir,
    };
    let mut remarks = outline.hints.clone();
    let chosen = source.photos(helpers.judge, done, run)?;
    remarks.extend(chosen.remarks);

    go_on(run.stop)?;
    let map = map_page(order.kind, input, outline, named, ground, dir)?;
    go_on(run.stop)?;
    let (texts, problems) = source.texts(&helpers.writers, done, run)?;
    remarks.extend(problems);
    go_on(run.stop)?;
    let (mut review, told) = source.filled(chosen.plan, chosen.photos, map, texts);
    choose_review_colours(&mut review);
    Ok((review, told, remarks))
}

/// What a review that was stored without its [`ReviewTold`] is told from by now. `outline` is
/// its list, which is as it was; of the year all may be gone that is not there any more.
pub fn told_anew(
    review: &Review,
    outline: &Outline,
    input: &ReviewInput,
    ground: &dyn Ground,
) -> ReviewTold {
    let Gathered {
        input,
        outline,
        named,
    } = Gathered::from(outline, input, ground);
    told_of(review, &outline, &input, &named)
}

/// What the list leaves of the year, without what is away for a while or gone, and with its
/// names.
struct Gathered {
    input: ReviewInput,
    outline: Outline,
    named: Named,
}

impl Gathered {
    fn from(outline: &Outline, input: &ReviewInput, ground: &dyn Ground) -> Gathered {
        let here = without_away(outline, input);
        let outline = still_there(&here, input);
        let input = taken(input, &here);
        let named = name_places(&input, &outline, ground);
        Gathered {
            outline: entitled(outline, &named),
            input,
            named,
        }
    }
}

/// What a review is made from, with the titles as they are printed.
struct Source<'a> {
    order: &'a ReviewOrder,
    outline: &'a Outline,
    input: &'a ReviewInput,
    named: &'a Named,
    dir: &'a Path,
}

#[cfg(test)]
mod tests;
