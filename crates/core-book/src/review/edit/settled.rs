//! What holds for every list, after whatever was done to it.

use std::collections::BTreeMap;

use time::Date;
use uuid::Uuid;

use super::super::naming::Sort;
use super::super::outline::NO_CHAPTER;
use super::super::{Chapter, ChapterKind, Outline};

/// Chapters stand after their first days, and none is without one.
pub(in crate::review) fn settle(outline: &mut Outline) {
    let is_empty = |chapter: &mut Chapter| chapter.days.is_empty();
    outline
        .emptied
        .extend(outline.chapters.extract_if(.., is_empty));
    let left_out = &outline.left_out;
    let waits = |chapter: &Chapter| left_out.iter().any(|l| l.chapter == Some(chapter.id));
    outline.emptied.retain(waits);
    outline.chapters.sort_by_cached_key(place);
    // There is one, or it is left out.
    if !outline.chapters.is_empty() || left_out.iter().any(|left| left.chapter.is_some()) {
        outline.hints.retain(|hint| hint != NO_CHAPTER);
    }
}

/// Where a chapter stands: of the same first day as in a new list, journeys before groups
/// and those before months.
fn place(chapter: &Chapter) -> (Option<Date>, u8, Option<Sort>, Uuid) {
    let kind = match chapter.kind {
        ChapterKind::Journey => 0,
        ChapterKind::Group => 1,
        ChapterKind::Month { .. } => 2,
    };
    let mut sorts: BTreeMap<Sort, usize> = BTreeMap::new();
    for sort in chapter.days.iter().filter_map(|day| Sort::of(day.what)) {
        *sorts.entry(sort).or_default() += 1;
    }
    // Of equal ones the first.
    let most = sorts.into_iter().rev().max_by_key(|(_, days)| *days);
    let first = chapter.days.first().map(|day| day.date);
    (first, kind, most.map(|(sort, _)| sort), chapter.id)
}
