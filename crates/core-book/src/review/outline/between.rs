//! What recordings have that are in no chapter.

use std::collections::{BTreeMap, HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::super::pieces::Piece;
use super::{OutlineDay, day};

/// For each of these recordings its days, without the photos that are in a chapter.
pub(super) fn between_days(
    between: &[Uuid],
    rest: Vec<Piece>,
    in_chapters: &HashSet<Uuid>,
) -> Vec<Vec<OutlineDay>> {
    let mut pieces: HashMap<Uuid, Vec<Piece>> = HashMap::new();
    for piece in rest {
        if let Some(id) = piece.recording {
            pieces.entry(id).or_default().push(piece);
        }
    }
    let of_each = between.iter().map(|id| pieces.remove(id));
    let of_each = of_each.map(|pieces| days_of(pieces.unwrap_or_default(), in_chapters));
    of_each.collect()
}

/// The days of a single recording without some of its photos; those that then have nothing
/// to show are none, but for the first.
pub(in crate::review) fn days_of(pieces: Vec<Piece>, without: &HashSet<Uuid>) -> Vec<OutlineDay> {
    let mut dates: BTreeMap<Date, Vec<Piece>> = BTreeMap::new();
    for mut piece in pieces {
        piece
            .photos
            .retain(|photo| !without.contains(&photo.offer.id));
        dates.entry(piece.date).or_default().push(piece);
    }
    let mut told = HashSet::new();
    let days = dates.iter();
    let days = days.map(|(date, pieces)| day(*date, pieces, &mut told));
    days.filter(|day| day.is_anything()).collect()
}
