//! Days of one kind, which are no journey.

use std::collections::BTreeMap;

use time::Date;

use super::ChapterKind;
use super::naming::Sort;
use super::pieces::{Draft, Piece, good};
use super::words::usable;

/// Five weeks.
const APART_DAYS: i64 = 35;
/// Either is enough for a chapter.
const DAYS: usize = 3;
const PHOTOS: usize = 10;

/// At most as many groups as there is `room` for, if some of a kind can be joined, and
/// the pieces that are in none.
pub(super) fn groups(pieces: Vec<Piece>, room: usize) -> (Vec<Draft>, Vec<Piece>) {
    let mut rest = Vec::new();
    let mut days: BTreeMap<(Sort, Date), Vec<Piece>> = BTreeMap::new();
    for piece in pieces {
        match Sort::of(piece.what) {
            Some(sort) => days.entry((sort, piece.date)).or_default().push(piece),
            None => rest.push(piece),
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    for ((sort, date), pieces) in days {
        let mut photos = pieces.iter().flat_map(|piece| &piece.photos);
        if !photos.any(|photo| usable(photo)) {
            rest.extend(pieces);
            continue;
        }
        let goes_on = |group: &&mut Group| {
            group.sort == sort && (date - group.last).whole_days() <= APART_DAYS
        };
        match groups.last_mut().filter(goes_on) {
            Some(group) => {
                group.last = date;
                group.pieces.extend(pieces);
            }
            None => groups.push(Group {
                sort,
                last: date,
                pieces,
            }),
        }
    }
    let mut chapters: Vec<(Group, usize)> = Vec::new();
    for group in groups {
        let mut dates: Vec<Date> = group.pieces.iter().map(|piece| piece.date).collect();
        dates.dedup();
        let photos = group.pieces.iter().flat_map(|piece| &piece.photos);
        let photos = good(photos.copied());
        if dates.len() >= DAYS || photos >= PHOTOS {
            chapters.push((group, photos));
        } else {
            rest.extend(group.pieces);
        }
    }
    join(&mut chapters, room);
    let drafts = chapters.into_iter();
    let drafts = drafts.map(|(group, _)| Draft::new(ChapterKind::Group, group.pieces));
    (drafts.collect(), rest)
}

struct Group<'a> {
    sort: Sort,
    last: Date,
    pieces: Vec<Piece<'a>>,
}

/// Joins the two neighbours of a kind with the fewest good photos, the first of equal
/// ones, until there is room for all. Groups of a kind are side by side, in the order
/// of time.
fn join(groups: &mut Vec<(Group, usize)>, room: usize) {
    while groups.len() > room {
        let pairs = groups.windows(2).enumerate();
        let pairs = pairs.filter(|(_, two)| two[0].0.sort == two[1].0.sort);
        let Some((at, _)) = pairs.min_by_key(|(_, two)| two[0].1 + two[1].1) else {
            return;
        };
        let (next, photos) = groups.remove(at + 1);
        let (group, before) = &mut groups[at];
        group.last = next.last;
        group.pieces.extend(next.pieces);
        *before += photos;
    }
}

#[cfg(test)]
mod tests;
