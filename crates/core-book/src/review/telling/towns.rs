//! Which towns a day is told by.

use uuid::Uuid;

use super::super::named::TOWN_M;
use super::super::{LinePoint, PhotoFrom, Place, ReviewFlight, ReviewPhoto, ReviewTour, Standing};
use super::metres;

/// So far apart one recording may end and the next begin and the day is still one way, with a
/// part that nobody recorded.
const GAP_M: f64 = 25_000.0;

pub(in crate::review) enum Towns<'a> {
    /// From where to where the day went, or one of its tours.
    Way(&'a Place, &'a Place),
    At(&'a Place),
    None,
}

impl<'a> Towns<'a> {
    /// Of a day called by a tour. `towns` are all of a day, `tours` those that were on it,
    /// and `photos` its photos in the order of time. `has_high`: it is told by a peak, a pass
    /// or a hut too, and nobody knows here on which of the tours that was.
    pub fn of_tours(
        towns: &[&'a Place],
        tours: &[&ReviewTour],
        photos: &[&ReviewPhoto],
        has_high: bool,
    ) -> Self {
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
        let mut tours = tours.to_vec();
        tours.sort_by_key(|tour| (tour.start, tour.id));
        // Partly by car nobody knows which part.
        let counts = |tour: &&ReviewTour| tour.standing == Standing::Counts;
        let way = |tour: &&ReviewTour| ways.iter().find(|(id, ..)| *id == tour.id);
        let is_one =
            tours.iter().all(counts) && tours.windows(2).all(|two| goes_on(two[0], two[1]));
        let ends = tours.first().and_then(way).zip(tours.last().and_then(way));
        let mut each = tours.iter().filter(|tour| counts(tour)).filter_map(way);
        let far = each.find(|(_, from, to)| from.name != to.name);
        match ends.filter(|_| is_one) {
            // There and back.
            Some(((_, from, _), (_, _, to))) if from.name == to.name => {}
            // Else they were all round trips, and nobody knows what was between them.
            Some(((_, from, _), (_, _, to))) if far.is_some() => return Towns::Way(from, to),
            // The way of one tour would be told as if it led over the pass of another.
            _ if tours.len() > 1 && has_high => return Towns::None,
            _ => {
                if let Some((_, from, to)) = far {
                    return Towns::Way(from, to);
                }
            }
        }
        // In the evening somebody may have been far from the tour.
        let on_it = |town: &&&Place| tours.iter().any(|tour| is_on(&tour.line, town));
        let first = ways.first().map(|(_, from, _)| *from);
        let first = first.or_else(|| towns.iter().find(on_it).copied());
        Self::at(first)
    }

    /// Of a day called by its flights: the evening may have been far from them.
    pub fn of_flights(
        towns: &[&'a Place],
        flights: &[&ReviewFlight],
        photos: &[&ReviewPhoto],
    ) -> Self {
        let from_it = photos.iter();
        let from_it = from_it.filter(|photo| matches!(photo.from, PhotoFrom::Flight(_)));
        let seen: Vec<[f64; 2]> = from_it.filter_map(|photo| photo.place).collect();
        let near = |town: &&&Place| {
            seen.iter().any(|at| is_near(*at, town))
                || flights.iter().any(|flight| is_on(&flight.line, town))
        };
        Self::at(towns.iter().find(near).copied())
    }

    /// Of a day called by what its photos show. Which of them do is not known here, so all
    /// have to be near the town, also those at home.
    pub fn of_photos(towns: &[&'a Place], photos: &[&ReviewPhoto]) -> Self {
        let taken: Vec<[f64; 2]> = photos.iter().filter_map(|photo| photo.place).collect();
        let near = |town: &&&Place| taken.iter().all(|at| is_near(*at, town));
        let town = towns.iter().find(near).filter(|_| !taken.is_empty());
        Self::at(town.copied())
    }

    pub fn at(town: Option<&'a Place>) -> Self {
        town.map_or(Towns::None, Towns::At)
    }
}

/// Whether the day went on with the second recording where the first had ended.
fn goes_on(first: &ReviewTour, second: &ReviewTour) -> bool {
    let gap = first.line.last().zip(second.line.first());
    first.activity == second.activity
        && first.end <= second.start
        && gap.is_some_and(|(end, start)| metres(end.at, start.at) <= GAP_M)
}

fn is_near(at: [f64; 2], town: &Place) -> bool {
    metres(at, town.at) <= TOWN_M
}

fn is_on(line: &[LinePoint], town: &Place) -> bool {
    line.iter().any(|point| is_near(point.at, town))
}
