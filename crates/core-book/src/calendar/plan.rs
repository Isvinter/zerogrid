//! Spreads the photos over the sheets of a year.

mod improve;
mod moments;
mod out;
mod score;
mod supply;
mod year;

use std::collections::HashMap;
use std::fmt;

use uuid::Uuid;

use self::improve::best_year;
pub(crate) use self::out::kept_out;
pub use self::out::shown_as_out;
pub(super) use self::score::ALIKE;
pub(crate) use self::score::cuts;
use self::supply::Supply;
pub(crate) use self::supply::{Scale, close, has_people, is_view, printable, same_time};
use super::{Cut, Offer, Shot, Wanted, arrange};
use crate::model::Kind;
use crate::picture::Measured;
use crate::select::Judgement;

/// A photo of the shortlist, after its copy was measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub offer: Offer,
    pub measured: Measured,
    /// `None`: no model judged it.
    pub mark: Option<Judgement>,
    /// Whether a model was asked and gave no answer that can be used.
    pub refused: bool,
}

impl Known {
    /// Whether a model found that it is none for a calendar or a book, or would not say.
    pub(crate) fn is_out(&self) -> bool {
        self.refused || self.mark.is_some_and(|mark| mark.kind == Kind::Unsuitable)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PlannedPhoto {
    pub id: Uuid,
    /// The month the photo is of, if it is another one than that of the sheet.
    pub from: Option<(i32, u8)>,
}

/// Without when it was taken, which is private.
impl fmt::Debug for PlannedPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("PlannedPhoto")
            .field("id", &self.id)
            .field("borrowed", &self.from.is_some())
            .finish()
    }
}

/// A month of the calendar. Without photos it has one empty field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSheet {
    pub cut: Cut,
    /// In the order of the fields of the cut.
    pub photos: Vec<PlannedPhoto>,
    /// The best photos for the sheet that stand nowhere, the best first.
    pub spare: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub cover: Option<Uuid>,
    pub sheets: [PlannedSheet; 12],
}

impl Plan {
    /// All photos in it, also those to exchange others for.
    pub(super) fn named(&self) -> impl Iterator<Item = Uuid> {
        let sheets = self.sheets.iter();
        let photos = sheets.flat_map(|sheet| {
            let photos = sheet.photos.iter().map(|photo| photo.id);
            photos.chain(sheet.spare.iter().copied())
        });
        photos.chain(self.cover)
    }
}

/// The most photos kept beside a sheet.
pub(super) const SPARE: usize = 8;

/// Chooses among the `lists` of the shortlist what stands on each sheet and on
/// the cover: a first proposal, made better by exchanges as long as its score
/// rises.
///
/// The same input gives the same plan, in whatever order it comes.
pub fn plan(known: &[Known], lists: &[Vec<Uuid>; 12], wanted: &Wanted) -> Plan {
    let supply = Supply::new(known, lists, wanted);
    let (year, cuts) = best_year(&supply);

    let sheets = std::array::from_fn(|sheet| {
        let photos = year.sheets[sheet].photos();
        // Every other one with a large field on one side is turned around.
        let same = cuts[..sheet].iter().filter(|&&cut| cut == cuts[sheet]);
        let cut = match same.count() % 2 {
            0 => cuts[sheet],
            _ => mirrored(cuts[sheet]),
        };
        let shots: Vec<Shot> = photos
            .iter()
            .map(|&photo| supply.photos[photo].shot.clone())
            .collect();
        let month = supply.months[sheet];
        let planned = |at: usize| {
            let photo = &supply.photos[photos[at]];
            PlannedPhoto {
                id: photo.shot.id,
                from: (photo.month != month).then_some((photo.year, photo.month as u8 + 1)),
            }
        };
        let spare = supply.lists[sheet].iter();
        let spare = spare.filter(|&&photo| !year.has(photo)).take(SPARE);
        PlannedSheet {
            cut,
            photos: arrange(&shots, cut).0.into_iter().map(planned).collect(),
            spare: spare.map(|&photo| supply.photos[photo].shot.id).collect(),
        }
    });
    Plan {
        cover: year.cover.map(|photo| supply.photos[photo].shot.id),
        sheets,
    }
}

/// How much each photo that [`plan`] can name is worth, from 0 to 1. `lists` and
/// all else as there.
pub(super) fn weights(
    known: &[Known],
    lists: &[Vec<Uuid>; 12],
    wanted: &Wanted,
) -> HashMap<Uuid, f32> {
    let photos = Supply::new(known, lists, wanted).photos.into_iter();
    photos.map(|p| (p.shot.id, p.shot.weight)).collect()
}

/// `cut` as in a mirror, if it has a large field on one side.
pub(crate) fn mirrored(cut: Cut) -> Cut {
    let others = Cut::of(cut.count()).iter().copied();
    let mut others = others.filter(|&other| other != cut && other.alike(cut));
    others.next().unwrap_or(cut)
}

#[cfg(test)]
mod tests;
