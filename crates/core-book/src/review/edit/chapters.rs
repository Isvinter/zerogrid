//! Chapters that are joined, split and made anew.

use time::Date;
use uuid::Uuid;

use super::super::outline::id_of;
use super::super::{Chapter, ChapterKind, Outline, OutlineDay, ReviewInput};
use super::{MOST_OF_KEYWORDS, OutlineEditError, fitting, proposed, put};

pub(super) fn is_month(chapter: &Chapter) -> bool {
    matches!(chapter.kind, ChapterKind::Month { .. })
}

/// Adds a chapter of these days.
pub(super) fn own_chapter(outline: &mut Outline, input: &ReviewInput, days: Vec<OutlineDay>) {
    let kind = match days.len() {
        0 | 1 => ChapterKind::Group,
        _ => ChapterKind::Journey,
    };
    add(outline, input, kind, true, days);
}

fn add(
    outline: &mut Outline,
    input: &ReviewInput,
    kind: ChapterKind,
    ticked: bool,
    days: Vec<OutlineDay>,
) -> Uuid {
    let id = free_id(outline, id_of(kind, &days));
    outline.chapters.push(Chapter {
        id,
        kind,
        title: String::new(),
        keywords: String::new(),
        ticked,
        own_title: false,
        days,
    });
    let title = proposed(outline, input, id);
    if let Some(chapter) = outline.chapters.last_mut() {
        chapter.title = title;
    }
    id
}

/// This id, or another one if a chapter has it or something left out was in one that had.
pub(in crate::review) fn free_id(outline: &Outline, mut id: Uuid) -> Uuid {
    let chapters = outline.chapters.iter().chain(&outline.emptied);
    let left_out = outline.left_out.iter().filter_map(|left| left.chapter);
    let taken: Vec<Uuid> = chapters.map(|chapter| chapter.id).chain(left_out).collect();
    while taken.contains(&id) {
        id = Uuid::new_v5(&id, &[]);
    }
    id
}

pub(super) fn join(
    outline: &mut Outline,
    input: &ReviewInput,
    id: Uuid,
) -> Result<(), OutlineEditError> {
    let at = outline.chapters.iter().position(|chapter| chapter.id == id);
    let at = at.filter(|at| at + 1 < outline.chapters.len());
    let at = at.ok_or(OutlineEditError::NotHere)?;
    if outline.chapters[at..=at + 1].iter().any(is_month) {
        return Err(OutlineEditError::Month);
    }
    let mut next = outline.chapters.remove(at + 1);
    let chapter = &mut outline.chapters[at];
    let keywords = [&chapter.keywords, &next.keywords].map(|words| words.trim());
    let keywords: Vec<&str> = keywords.into_iter().filter(|k| !k.is_empty()).collect();
    chapter.keywords = fitting(keywords.join(", "), MOST_OF_KEYWORDS)?;
    if next.kind == ChapterKind::Journey {
        chapter.kind = ChapterKind::Journey;
    }
    if chapter.ticked != next.ticked {
        // What was not in the book is not to come in by this.
        let without = if chapter.ticked {
            &mut next
        } else {
            &mut *chapter
        };
        without.days.iter_mut().for_each(|day| day.ticked = false);
        chapter.ticked = true;
    }
    for day in next.days {
        put(&mut chapter.days, day, input);
    }
    for left in &mut outline.left_out {
        if left.chapter == Some(next.id) {
            left.chapter = Some(id);
        }
    }
    Ok(())
}

pub(super) fn split(
    outline: &mut Outline,
    input: &ReviewInput,
    id: Uuid,
    from: Date,
) -> Result<(), OutlineEditError> {
    let chapter = super::chapter_of(outline, id)?;
    if is_month(chapter) {
        return Err(OutlineEditError::Month);
    }
    let at = chapter.days.iter().position(|day| day.date == from);
    let at = at.ok_or(OutlineEditError::NotHere)?;
    if at == 0 {
        return Err(OutlineEditError::OnlyDay);
    }
    let days = chapter.days.split_off(at);
    let (kind, ticked) = (chapter.kind, chapter.ticked);
    let part = add(outline, input, kind, ticked, days);
    // What was left out of these days belongs to them.
    for left in &mut outline.left_out {
        if left.chapter == Some(id) && left.day.date >= from {
            left.chapter = Some(part);
        }
    }
    Ok(())
}
