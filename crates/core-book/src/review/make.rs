//! Makes a review from its outline, so that it can be stopped at any time and go on
//! later from what is finished.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    Chapter, ChapterTexts, Ground, Named, Outline, Review, ReviewInput, ReviewOrder, ReviewWriters,
    choose_review_colours, map_page, name_places,
};
use crate::BookError;
use crate::model::Judge;
use crate::work::{Done, Halt, OnGone, Stage, go_on};

mod filled;
mod photos;
mod placed;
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
/// Only chapters and days with a tick are in it. A title of a chapter that is not the
/// one [`outline`](super::outline) gives it is the user's own and stays; all others get
/// the name of their places. The id of the review is nil: whoever stores it gives it
/// one. Also returns what the user should know of it, in German, without names and paths.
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
) -> Result<(Review, Vec<String>), Halt> {
    go_on(run.stop)?;
    let named = name_places(input, outline, ground);
    let titles = titles(order, outline, input, &named);
    let mut entitled = outline.clone();
    for (chapter, title) in entitled.chapters.iter_mut().zip(titles) {
        chapter.title = title;
    }
    let source = Source {
        order,
        outline: &entitled,
        input,
        named: &named,
        dir,
    };
    let mut remarks = outline.hints.clone();
    let chosen = source.photos(helpers.judge, done, run)?;
    remarks.extend(chosen.remarks);

    go_on(run.stop)?;
    let map = map_page(order.kind, input, &entitled, &named, ground, dir)?;
    go_on(run.stop)?;
    let (texts, problems) = source.texts(&helpers.writers, done, run)?;
    remarks.extend(problems);
    go_on(run.stop)?;
    let mut review = source.filled(chosen.plan, chosen.photos, map, texts);
    choose_review_colours(&mut review);
    Ok((review, remarks))
}

/// What a review is made from, with the titles as they are printed.
struct Source<'a> {
    order: &'a ReviewOrder,
    outline: &'a Outline,
    input: &'a ReviewInput,
    named: &'a Named,
    dir: &'a Path,
}

/// For each chapter its title.
fn titles(
    order: &ReviewOrder,
    outline: &Outline,
    input: &ReviewInput,
    named: &Named,
) -> Vec<String> {
    let given = super::outline(input, order).chapters.into_iter();
    let given: HashMap<Uuid, String> = given.map(|chapter| (chapter.id, chapter.title)).collect();
    let chapters = outline.chapters.iter().zip(&named.titles);
    let title = |(chapter, name): (&Chapter, &String)| match given.get(&chapter.id) {
        Some(title) if *title != chapter.title => chapter.title.clone(),
        _ => name.clone(),
    };
    chapters.map(title).collect()
}

#[cfg(test)]
mod tests;
