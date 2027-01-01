//! What a recording has that is in no chapter.

use std::collections::{BTreeMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::super::pieces::Piece;
use super::{OutlineDay, day};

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
