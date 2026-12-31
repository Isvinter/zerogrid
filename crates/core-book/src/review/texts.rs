//! The texts of all chapters of a review.

use super::facts::chapter_facts;
use super::plain::plain_text;
use super::story::{Subject, write_all};
use super::telling::{Telling, Things};
use super::{
    ChapterKind, ChapterTexts, Named, Outline, ReviewInput, ReviewKind, ReviewWriters, TextRun,
};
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
    let chapters = &source.outline.chapters;
    // `named` has the days of all chapters one after the other.
    let mut places = &source.named.days[..];
    let (mut subjects, mut at) = (Vec::new(), Vec::new());
    for (i, chapter) in chapters.iter().enumerate() {
        let (these, rest) = places.split_at(chapter.days.len().min(places.len()));
        places = rest;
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
        });
        at.push(i);
    }
    let (told, problems) = write_all(&subjects, writers, done, run)?;
    let mut texts = vec![String::new(); chapters.len()];
    for (i, text) in at.into_iter().zip(told) {
        texts[i] = text;
    }
    Ok((texts, problems))
}

#[cfg(test)]
mod tests;
