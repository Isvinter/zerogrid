//! The texts of all chapters of a review.

use super::facts::chapter_facts;
use super::plain::plain_text;
use super::story::{Subject, write_all};
use super::telling::{Telling, Things};
use super::{ChapterKind, ChapterTexts, Named, Outline, ReviewInput, ReviewWriters, TextRun};
use crate::checks::speaks;
use crate::work::Halt;

/// For each chapter its text, and what the user should know. Months have none, nor have
/// chapters that are not ticked. `titles` are those in the book, one for each chapter;
/// where one is missing, it is that of `named`. It goes on from what `done` has.
pub fn write_review(
    outline: &Outline,
    input: &ReviewInput,
    named: &Named,
    titles: &[String],
    writers: &ReviewWriters,
    done: &mut ChapterTexts,
    run: &TextRun,
) -> Result<(Vec<String>, Vec<String>), Halt> {
    let things = Things::of(input);
    // `named` has the days of all chapters one after the other.
    let mut places = &named.days[..];
    let (mut subjects, mut at) = (Vec::new(), Vec::new());
    for (i, chapter) in outline.chapters.iter().enumerate() {
        let (these, rest) = places.split_at(chapter.days.len().min(places.len()));
        places = rest;
        if !chapter.ticked || matches!(chapter.kind, ChapterKind::Month { .. }) {
            continue;
        }
        let telling = Telling::of(chapter, these, &things);
        let title = titles.get(i).or_else(|| named.titles.get(i));
        let facts = chapter_facts(&telling);
        subjects.push(Subject {
            id: chapter.id,
            title: title.unwrap_or(&chapter.title).clone(),
            plain: plain_text(&telling),
            // Only the user's own words in them do.
            speaks: speaks(&facts),
            facts,
        });
        at.push(i);
    }
    let (told, problems) = write_all(&subjects, writers, done, run)?;
    let mut texts = vec![String::new(); outline.chapters.len()];
    for (i, text) in at.into_iter().zip(told) {
        texts[i] = text;
    }
    Ok((texts, problems))
}

#[cfg(test)]
mod tests;
