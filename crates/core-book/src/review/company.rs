//! Whether the family was there. Who rides alone for days takes photos as well, but they
//! are not of the family. Only what somebody did alone is to be missing, nothing else.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use time::Date;
use uuid::Uuid;

use super::home::is_away;
use super::pieces::{Piece, apart, of_photos};
use super::{DayKind, ReviewKind, ReviewOrder, ReviewPhoto};
use crate::calendar::shows_people;
use crate::describe::{fits, folded};

/// So many who are known make a family.
const TOGETHER: usize = 2;
/// On so many photos somebody the user chose is enough, and so is somebody known who is
/// there with others.
const OFTEN: usize = 3;
/// A small child is there with somebody, on so many photos.
const WITH_CHILD: usize = 2;
const CHILD: &str = "kind kinder kleinkind* baby babys saugling* saeugling*";

/// Asked of each journey and each day outdoors a book for the family may tell of.
pub(super) struct Company<'a> {
    /// Only in a book for the family, and only if enough are known by name.
    matters: bool,
    chosen: &'a [Uuid],
    home: Option<[f64; 2]>,
    /// How many were left out that have one known person, and that have only others.
    alone: usize,
    unknown: usize,
}

impl<'a> Company<'a> {
    pub fn of(pieces: &[Piece], order: &'a ReviewOrder, home: Option<[f64; 2]>) -> Company<'a> {
        let photos = pieces.iter().flat_map(|piece| &piece.photos).copied();
        Company {
            matters: order.kind == ReviewKind::Family && known(photos).len() >= TOGETHER,
            chosen: &order.persons,
            home,
            alone: 0,
            unknown: 0,
        }
    }

    /// What is left of a journey, and what was not of it. One with most of its days outdoors
    /// is the family's as a whole or not at all; of another one, as to a city, only single
    /// days may be missing.
    pub fn on_journey<'p>(&mut self, pieces: Vec<Piece<'p>>) -> (Vec<Piece<'p>>, Vec<Piece<'p>>) {
        if !self.matters {
            return (pieces, Vec::new());
        }
        // Photos without a place may have been sent from home.
        let of_it = pieces.iter().filter(|piece| piece.what != DayKind::Home);
        let dates: BTreeSet<Date> = of_it.clone().map(|piece| piece.date).collect();
        let outdoors = of_it.clone().filter(|piece| piece.what.is_outdoors());
        let outdoors: BTreeSet<Date> = outdoors.map(|piece| piece.date).collect();
        if 2 * outdoors.len() <= dates.len() {
            return (self.on_days(pieces), Vec::new());
        }
        let photos = of_it.flat_map(|piece| self.telling(piece));
        let photos: Vec<&ReviewPhoto> = photos.collect();
        if self.are_family(&photos) {
            return (pieces, Vec::new());
        }
        let others = pieces.into_iter().flat_map(|piece| self.at_home(piece));
        (Vec::new(), others.collect())
    }

    /// Without what was outdoors on days the family was not there.
    pub fn on_days<'p>(&mut self, pieces: Vec<Piece<'p>>) -> Vec<Piece<'p>> {
        if !self.matters {
            return pieces;
        }
        let mut days: BTreeMap<Date, Vec<&'p ReviewPhoto>> = BTreeMap::new();
        for piece in pieces.iter().filter(|piece| piece.what.is_outdoors()) {
            let telling = self.telling(piece);
            days.entry(piece.date).or_default().extend(telling);
        }
        days.retain(|_, photos| self.are_family(photos));
        let left = pieces.into_iter().flat_map(|piece| {
            match piece.what.is_outdoors() && !days.contains_key(&piece.date) {
                true => self.around(&piece),
                false => vec![piece],
            }
        });
        left.collect()
    }

    /// What the user should know of it.
    pub fn hints(&self) -> Vec<String> {
        let told = |count, who| match count {
            0 => None,
            1 => Some(format!("1 Unternehmung {who} fehlt im Familienbuch")),
            n => Some(format!("{n} Unternehmungen {who} fehlen im Familienbuch")),
        };
        let alone = told(self.alone, "mit nur einer bekannten Person");
        let unknown = told(self.unknown, "ohne bekannte Person");
        alone.into_iter().chain(unknown).collect()
    }

    /// The photos that tell who was there: of a recording not those taken at home before or
    /// after it, and in a town only those that know where they were taken.
    fn telling<'p>(&self, piece: &Piece<'p>) -> Vec<&'p ReviewPhoto> {
        let was_there = |photo: &&ReviewPhoto| match piece.what {
            DayKind::Away => photo.place.is_some(),
            _ => {
                let away = photo.place.is_some_and(|place| is_away(self.home, place));
                away || piece.is_during(photo)
            }
        };
        piece.photos.iter().copied().filter(was_there).collect()
    }

    /// What was taken before and after a recording, as if there were none.
    fn around<'p>(&self, piece: &Piece<'p>) -> Vec<Piece<'p>> {
        let photos = piece.photos.iter().copied();
        let photos = photos.filter(|photo| !piece.is_during(photo)).collect();
        let (away, at_home) = apart(photos, self.home);
        let away = of_photos(piece.date, DayKind::Away, away);
        let at_home = of_photos(piece.date, DayKind::Home, at_home);
        away.into_iter().chain(at_home).collect()
    }

    /// What is left of a piece of a journey somebody made alone.
    fn at_home<'p>(&self, piece: Piece<'p>) -> Vec<Piece<'p>> {
        let mut left = match piece.what {
            DayKind::Home => vec![piece],
            DayKind::Away => {
                let photos = piece.photos.iter().copied();
                let sent = photos.filter(|photo| photo.place.is_none()).collect();
                Vec::from_iter(of_photos(piece.date, DayKind::Home, sent))
            }
            _ => self.around(&piece),
        };
        left.retain(|piece| piece.what == DayKind::Home);
        left
    }

    /// Whether these photos of one undertaking show the family. If not, it is counted.
    fn are_family(&mut self, photos: &[&ReviewPhoto]) -> bool {
        let known = known(photos.iter().copied());
        let count = |fits: &dyn Fn(&ReviewPhoto) -> bool| {
            let photos = photos.iter().filter(|photo| fits(photo));
            photos.count()
        };
        let mut chosen = self.chosen.iter();
        if known.len() >= TOGETHER
            || chosen.any(|who| count(&|photo| photo.offer.persons.contains(who)) >= OFTEN)
            || count(&has_known_with_others) >= OFTEN
            || count(&has_child) >= WITH_CHILD
        {
            return true;
        }
        self.alone += usize::from(known.len() == 1);
        let strangers = known.is_empty() && count(&|photo| shows_people(&photo.offer)) > 0;
        self.unknown += usize::from(strangers);
        false
    }
}

fn known<'p>(photos: impl Iterator<Item = &'p ReviewPhoto>) -> HashSet<&'p Uuid> {
    photos.flat_map(|photo| &photo.offer.persons).collect()
}

fn has_known_with_others(photo: &ReviewPhoto) -> bool {
    let offer = &photo.offer;
    !offer.persons.is_empty() && (offer.people as usize).max(offer.faces.len()) >= 2
}

fn has_child(photo: &ReviewPhoto) -> bool {
    let is_child = |word: &String| folded(word).split(' ').any(|part| fits(part, CHILD));
    photo.words.iter().any(is_child)
}

#[cfg(test)]
mod tests;
