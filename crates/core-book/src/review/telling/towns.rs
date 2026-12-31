//! Which towns a day is told by.

use uuid::Uuid;

use super::super::named::TOWN_M;
use super::super::{PhotoFrom, Place, ReviewPhoto, ReviewTour, Standing};
use super::metres;

pub(in crate::review) enum Towns<'a> {
    /// From where to where one of its tours went.
    Way(&'a Place, &'a Place),
    At(&'a Place),
    None,
}

impl<'a> Towns<'a> {
    /// `towns` are all of a day, `tours` those that were on it, and `photos` its photos in
    /// the order of time.
    pub fn of(towns: &[&'a Place], tours: &[&ReviewTour], photos: &[&ReviewPhoto]) -> Self {
        let near = |at: [f64; 2]| {
            let near = towns.iter().map(|town| (metres(at, town.at), *town));
            let near = near.filter(|(away, _)| *away <= TOWN_M);
            near.min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, town)| town)
        };
        // Where each tour was first and last.
        let mut ways: Vec<(Uuid, &Place, &Place)> = Vec::new();
        for photo in photos {
            let PhotoFrom::Tour(id) = photo.from else {
                continue;
            };
            let Some(town) = photo.place.and_then(near) else {
                continue;
            };
            match ways.iter_mut().find(|(tour, ..)| *tour == id) {
                Some((_, _, last)) => *last = town,
                None => ways.push((id, town, town)),
            }
        }
        // Partly by car nobody knows which part.
        let counts = |id: Uuid| {
            let tour = tours.iter().find(|tour| tour.id == id);
            tour.is_some_and(|tour| tour.standing == Standing::Counts)
        };
        let mut far = ways.iter().filter(|(_, from, to)| from.name != to.name);
        if let Some((_, from, to)) = far.find(|(id, ..)| counts(*id)) {
            return Towns::Way(from, to);
        }
        // In the evening somebody may have been far from the tour.
        let on_it = |town: &&&Place| {
            let mut points = tours.iter().flat_map(|tour| &tour.line);
            tours.is_empty() || points.any(|point| metres(point.at, town.at) <= TOWN_M)
        };
        let first = ways.first().map(|(_, from, _)| *from);
        let first = first.or_else(|| towns.iter().find(on_it).copied());
        first.map_or(Towns::None, Towns::At)
    }
}
