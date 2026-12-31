//! Whether the family was there. Who rides alone for days takes photos as well, but they
//! are not of the family.

use std::collections::{BTreeMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::pieces::Piece;
use super::{ReviewKind, ReviewOrder, ReviewPhoto};

/// So many who are known make a family.
const TOGETHER: usize = 2;
/// On so many photos of a journey somebody the user chose is enough.
const OF_CHOSEN: usize = 3;

/// Asked of each journey and each day outdoors a book for the family may tell of.
pub(super) struct Company<'a> {
    /// Only in a book for the family, and only if anybody is known by name.
    matters: bool,
    chosen: &'a [Uuid],
    /// How many were left out that have one known person.
    alone: usize,
}

impl<'a> Company<'a> {
    pub fn of(pieces: &[Piece], order: &'a ReviewOrder) -> Company<'a> {
        let mut photos = pieces.iter().flat_map(|piece| &piece.photos);
        let named = photos.any(|photo| !photo.offer.persons.is_empty());
        Company {
            matters: order.kind == ReviewKind::Family && named,
            chosen: &order.persons,
            alone: 0,
        }
    }

    /// Whether a journey is one of the family, over all its days. One to a city always is.
    pub fn on_journey(&mut self, pieces: &[Piece]) -> bool {
        if !self.matters || !pieces.iter().any(|piece| piece.what.is_outdoors()) {
            return true;
        }
        let photos = || pieces.iter().flat_map(|piece| &piece.photos).copied();
        let often = |who: &Uuid| {
            let with = photos().filter(|photo| photo.offer.persons.contains(who));
            with.count() >= OF_CHOSEN
        };
        self.chosen.iter().any(often) || self.are_enough(photos())
    }

    /// Without what was outdoors on days the family was not there.
    pub fn on_days<'p>(&mut self, pieces: Vec<Piece<'p>>) -> Vec<Piece<'p>> {
        if !self.matters {
            return pieces;
        }
        let mut days: BTreeMap<Date, Vec<&'p ReviewPhoto>> = BTreeMap::new();
        for piece in pieces.iter().filter(|piece| piece.what.is_outdoors()) {
            days.entry(piece.date).or_default().extend(&piece.photos);
        }
        days.retain(|_, photos| self.are_enough(photos.iter().copied()));
        let mut pieces = pieces;
        pieces.retain(|piece| !piece.what.is_outdoors() || days.contains_key(&piece.date));
        pieces
    }

    /// What the user should know of it.
    pub fn hint(&self) -> Option<String> {
        let missing = match self.alone {
            0 => return None,
            1 => "1 Unternehmung mit nur einer bekannten Person fehlt".to_owned(),
            n => format!("{n} Unternehmungen mit nur einer bekannten Person fehlen"),
        };
        Some(format!("{missing} im Familienbuch"))
    }

    fn are_enough<'p>(&mut self, photos: impl Iterator<Item = &'p ReviewPhoto>) -> bool {
        let known: HashSet<&Uuid> = photos.flat_map(|photo| &photo.offer.persons).collect();
        self.alone += usize::from(known.len() == 1);
        known.len() >= TOGETHER
    }
}

#[cfg(test)]
mod tests;
