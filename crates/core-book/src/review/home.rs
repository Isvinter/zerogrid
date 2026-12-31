//! Where the user lives, as far as tours and photos tell.

use std::collections::{BTreeMap, BTreeSet};

use core_track::geo::haversine_m;

use super::ReviewInput;

/// The side of the fields places are counted in, in degrees.
const FIELD: f64 = 0.02;
pub(super) const AROUND_HOME_M: f64 = 15_000.0;

/// The middle of the field where most tours begin and most days have photos; of
/// equal ones the furthest south, then west. It is reckoned each time, never stored
/// and never shown.
pub(super) fn home(input: &ReviewInput) -> Option<[f64; 2]> {
    let begins = input.tours.iter().filter_map(|tour| tour.line.first());
    let begins = begins.filter_map(|point| field(point.at));
    let days: BTreeSet<_> = input
        .photos
        .iter()
        .filter_map(|photo| Some((photo.offer.taken.date(), field(photo.place?)?)))
        .collect();
    let mut points: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    for field in begins.chain(days.into_iter().map(|(_, field)| field)) {
        *points.entry(field).or_default() += 1;
    }
    let most = points.values().copied().max()?;
    let (south, west) = points.into_iter().find(|(_, n)| *n == most)?.0;
    Some([south, west].map(|field| (f64::from(field) + 0.5) * FIELD))
}

fn field([lat, lon]: [f64; 2]) -> Option<(i32, i32)> {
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
