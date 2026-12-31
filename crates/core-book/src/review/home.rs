//! Where the user lives, as far as tours and photos tell.

use std::collections::BTreeMap;

use core_track::geo::haversine_m;
use time::Date;

use super::{Been, ReviewInput};

/// The side of the fields places are counted in, in degrees.
const FIELD: f64 = 0.02;
pub(super) const AROUND_HOME_M: f64 = 15_000.0;

/// So often a day of the period counts: who moved lives where the review is from.
const OF_THE_PERIOD: usize = 2;

/// The middle of the field where most tours begin and most days have photos, in the
/// review and around it; of equal ones the furthest south, then west. It is reckoned each
/// time, never stored and never shown.
pub(super) fn home(input: &ReviewInput) -> Option<[f64; 2]> {
    let points = points(input);
    let most = points.values().copied().max()?;
    let found = points.into_iter().find(|(_, n)| *n == most)?;
    Some(middle(found.0))
}

/// Whether home is less than 1.5 times as strong as another place that is not near it.
pub(super) fn is_unsure(input: &ReviewInput) -> bool {
    let Some(home) = home(input) else {
        return false;
    };
    let points = points(input);
    let most = points.values().copied().max().unwrap_or_default();
    let others = points.into_iter();
    let others = others.filter(|(field, _)| is_away(Some(home), middle(*field)));
    let next = others.map(|(_, n)| n).max().unwrap_or_default();
    2 * most < 3 * next
}

type Field = (i32, i32);

/// How strong each field is.
fn points(input: &ReviewInput) -> BTreeMap<Field, usize> {
    let weight = |been: &Been| if been.within { OF_THE_PERIOD } else { 1 };
    let begins = input.tours.iter().filter_map(|tour| tour.line.first());
    let begins = begins.map(|point| (point.at, OF_THE_PERIOD));
    let around = input.around.iter().filter(|been| been.begin);
    let begins = begins.chain(around.map(|been| (been.at, weight(been))));

    let photos = input.photos.iter();
    let photos =
        photos.filter_map(|photo| Some((photo.offer.taken.date(), photo.place?, OF_THE_PERIOD)));
    let around = input.around.iter().filter(|been| !been.begin);
    let around = around.map(|been| (been.day, been.at, weight(been)));
    // A day counts once, however many photos it has.
    let mut days: BTreeMap<(Date, Field), usize> = BTreeMap::new();
    for (day, at, weight) in photos.chain(around) {
        if let Some(field) = field(at) {
            let known = days.entry((day, field)).or_default();
            *known = weight.max(*known);
        }
    }

    let mut points: BTreeMap<Field, usize> = BTreeMap::new();
    let begins = begins.filter_map(|(at, weight)| Some((field(at)?, weight)));
    let days = days.into_iter().map(|((_, field), weight)| (field, weight));
    for (field, weight) in begins.chain(days) {
        *points.entry(field).or_default() += weight;
    }
    points
}

fn middle((south, west): Field) -> [f64; 2] {
    [south, west].map(|field| (f64::from(field) + 0.5) * FIELD)
}

fn field([lat, lon]: [f64; 2]) -> Option<Field> {
    let number = |degrees: f64| (degrees / FIELD).floor() as i32;
    (lat.is_finite() && lon.is_finite()).then(|| (number(lat), number(lon)))
}

/// Whether a place is further than 15 km from home.
pub(super) fn is_away(home: Option<[f64; 2]>, place: [f64; 2]) -> bool {
    home.is_none_or(|home| metres(home, place) > AROUND_HOME_M)
}

pub(super) fn metres(a: [f64; 2], b: [f64; 2]) -> f64 {
    haversine_m(a[0], a[1], b[0], b[1])
}

#[cfg(test)]
mod tests;
