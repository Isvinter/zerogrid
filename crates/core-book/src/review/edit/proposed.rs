//! What chapters are called as long as the user gives them no title.

use std::collections::{BTreeMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::super::home::home;
use super::super::naming::titles;
use super::super::pieces::{Draft, Piece, pieces};
use super::super::{Chapter, DayKind, Outline, OutlineDay, ReviewInput};
use super::is_recorded;

/// Gives all chapters the title [`outline`](super::super::outline) would give them, but for
/// those with one of the user's own. No two are the same, so one may change with another.
pub(in crate::review) fn propose_titles(outline: &mut Outline, input: &ReviewInput) {
    let mut dates: BTreeMap<Date, Vec<Piece>> = BTreeMap::new();
    for piece in pieces(input, Date::MIN..=Date::MAX, home(input)) {
        dates.entry(piece.date).or_default().push(piece);
    }
    let drafts = outline
        .chapters
        .iter()
        .map(|chapter| draft(chapter, &dates));
    let titles = titles(&drafts.collect::<Vec<_>>());
    for (chapter, title) in outline.chapters.iter_mut().zip(titles) {
        if !chapter.own_title {
            chapter.title = title;
        }
    }
}

/// The chapter with the pieces its days are made of.
fn draft<'a>(chapter: &Chapter, dates: &BTreeMap<Date, Vec<Piece<'a>>>) -> Draft<'a> {
    let recorded = chapter.days.iter();
    let recorded = recorded.flat_map(OutlineDay::recordings);
    let recorded: HashSet<Uuid> = recorded.copied().collect();
    let of_day = |day: &OutlineDay| {
        let photos: HashSet<Uuid> = day.photos.iter().copied().collect();
        let of_it = |piece: &&Piece| {
            // A tour goes on, though it is told of on its first day only.
            piece.recording.is_some_and(|id| recorded.contains(&id))
                || piece.photos.iter().any(|p| photos.contains(&p.offer.id))
        };
        let pieces = dates.get(&day.date).into_iter().flatten().filter(of_it);
        let mut pieces: Vec<Piece> = pieces.cloned().collect();
        if !is_recorded(day) {
            // The user may call it something else.
            for piece in &mut pieces {
                piece.what = day.what;
                piece.in_mountains = day.what == DayKind::Mountains;
            }
        }
        (day.date, pieces)
    };
    Draft {
        kind: chapter.kind,
        days: chapter.days.iter().map(of_day).collect(),
    }
}
