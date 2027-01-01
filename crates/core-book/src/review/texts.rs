//! The texts of all chapters of a review.

use time::Date;

use super::facts::chapter_facts;
use super::plain::plain_text;
use super::story::{Subject, write_all};
use super::telling::{Telling, Things};
use super::{
    Chapter, ChapterKind, ChapterTexts, Named, Outline, Place, ReviewInput, ReviewKind,
    ReviewWriters, TextRun,
};
use crate::checks::Unsaid;
use crate::work::Halt;

/// What the chapters are told from.
pub struct ChapterSource<'a> {
    /// A book for the family tells no values.
    pub kind: ReviewKind,
    pub outline: &'a Outline,
    pub input: &'a ReviewInput,
    pub named: &'a Named,
    /// Those in the book, one for each chapter; where one is missing, it is that of
    /// `named`.
    pub titles: &'a [String],
}

/// For each chapter its text, and what the user should know. Months have none, nor have
/// chapters that are not ticked. It goes on from what `done` has.
pub fn write_review(
    source: &ChapterSource,
    writers: &ReviewWriters,
    done: &mut ChapterTexts,
    run: &TextRun,
) -> Result<(Vec<String>, Vec<String>), Halt> {
    let things = Things::of(source.input, source.kind);
    let chapters = source.named.by_chapter(source.outline);
    let (mut subjects, mut at) = (Vec::new(), Vec::new());
    for (i, (chapter, these)) in chapters.enumerate() {
        if !chapter.ticked || matches!(chapter.kind, ChapterKind::Month { .. }) {
            continue;
        }
        let telling = Telling::of(chapter, these, &things);
        let title = source.titles.get(i).or_else(|| source.named.titles.get(i));
        subjects.push(Subject {
            id: chapter.id,
            title: title.unwrap_or(&chapter.title).clone(),
            facts: chapter_facts(&telling),
            plain: plain_text(&telling),
            unsaid: unsaid(source.named, chapter, these),
            again: None,
        });
        at.push(i);
    }
    let (told, problems) = write_all(&subjects, writers, done, run)?;
    let mut texts = vec![String::new(); source.outline.chapters.len()];
    for (i, text) in at.into_iter().zip(told) {
        texts[i] = text;
    }
    Ok((texts, problems))
}

/// The settlements near home that the text of a chapter with these places may not say.
/// Nobody else learns of them, as a book tells nothing of where its owner lives.
pub(super) fn unsaid(named: &Named, chapter: &Chapter, these: &[(Date, Vec<Place>)]) -> Unsaid {
    let places = these.iter().flat_map(|(_, places)| places);
    unsaid_but(&named.near_home, places, &[&chapter.keywords])
}

/// Those `near_home` but the `places` of a chapter and what is in the `own` words of the
/// user for it.
pub(super) fn unsaid_but<'a>(
    near_home: &[String],
    places: impl Iterator<Item = &'a Place>,
    own: &[&str],
) -> Unsaid {
    let mut allowed: Vec<&str> = places.map(|place| place.name.as_str()).collect();
    allowed.extend(own);
    Unsaid::of(near_home, &allowed.join("\n"))
}

#[cfg(test)]
mod tests;
