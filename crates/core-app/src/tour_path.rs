//! Where a tour went and when, to tell what was taken on it.

#[cfg(test)]
mod tests;

use std::ops::RangeInclusive;

use core_storage::PhotoContent;
use core_track::Track;
use core_track::geo::EARTH_RADIUS_M;
use uuid::Uuid;

use crate::tour_import::{section_for_time, section_ranges};
use crate::{App, AppError};

const M_PER_DEG: f64 = EARTH_RADIUS_M * std::f64::consts::PI / 180.0;

/// After a longer pause there is no tour any more: a clock was wrong, or somebody
/// went on with the recording another day.
const PAUSE_MS: i64 = 24 * 3_600_000;

/// How many lines share a box.
const LINES: usize = 64;

/// The track of a tour, loaded once for many questions. Without `Debug`: where
/// somebody was is private.
#[derive(Default)]
pub struct TourPath {
    /// Time, latitude and longitude of the points with a time, by that: a clock may
    /// have been wrong for some of them.
    timed: Vec<(i64, f64, f64)>,
    /// Of its sections, in their order.
    ids: Vec<Uuid>,
    /// Of the sections with times.
    ranges: Vec<(Uuid, i64, i64)>,
    pieces: Vec<Piece>,
}

/// Some points in a row, at least two, and the box around them: most places are
/// too far from it to look at each line.
struct Piece {
    /// Latitude and longitude, as the corners are.
    points: Vec<(f64, f64)>,
    least: (f64, f64),
    most: (f64, f64),
}

impl Piece {
    fn new(points: Vec<(f64, f64)>) -> Self {
        let corner = |of: fn(f64, f64) -> f64, from: f64| {
            let grow = |(lat, lon), point: &(f64, f64)| (of(lat, point.0), of(lon, point.1));
            points.iter().fold((from, from), grow)
        };
        Piece {
            least: corner(f64::min, f64::INFINITY),
            most: corner(f64::max, f64::NEG_INFINITY),
            points,
        }
    }
}

/// The lines of each section by itself: between two sections there is none.
fn pieces_of(track: &Track) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for segment in &track.segments {
        let points: Vec<_> = segment.points.iter().map(|p| (p.lat, p.lon)).collect();
        match points.as_slice() {
            [] => {}
            [only] => pieces.push(Piece::new(vec![*only; 2])),
            points => {
                // Each begins with the last point of the one before.
                let begins = (0..points.len() - 1).step_by(LINES);
                let piece = |begin| {
                    let end = points.len().min(begin + LINES + 1);
                    Piece::new(points[begin..end].to_vec())
                };
                pieces.extend(begins.map(piece));
            }
        }
    }
    pieces
}

/// How far the origin of a plane is from the line between two points of it.
fn to_line((ax, ay): (f64, f64), (bx, by): (f64, f64)) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let square = dx * dx + dy * dy;
    let along = match square > 0.0 {
        true => (-(ax * dx + ay * dy) / square).clamp(0.0, 1.0),
        false => 0.0,
    };
    (ax + along * dx).hypot(ay + along * dy)
}

impl App {
    /// The path of a tour or a flight; an empty one while its points are not on
    /// this computer.
    pub fn tour_path(&self, id: Uuid) -> Result<TourPath, AppError> {
        let (track, ids) = {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            storage.track(id)?;
            let track = match crate::sync::points_not_here(storage, id)? {
                true => Track::default(),
                false => storage.load_track(id)?,
            };
            (track, storage.segment_ids(id)?)
        };
        Ok(TourPath::new(&track, ids))
    }

    /// The photos that were taken in this time on tours and flights, and all of
    /// `track`.
    pub fn photos_around(
        &self,
        track: Uuid,
        time_ms: RangeInclusive<i64>,
    ) -> Result<Vec<PhotoContent>, AppError> {
        let inner = self.shared.inner();
        Ok(inner.storage.photos_around(track, time_ms)?)
    }
}

impl TourPath {
    fn new(track: &Track, ids: Vec<Uuid>) -> Self {
        let points = track.segments.iter().flat_map(|segment| &segment.points);
        let timed = points.filter_map(|p| Some((p.time_ms?, p.lat, p.lon)));
        let mut timed: Vec<_> = timed.collect();
        timed.sort_by_key(|(time_ms, _, _)| *time_ms);
        TourPath {
            timed,
            ranges: section_ranges(track, &ids),
            pieces: pieces_of(track),
            ids,
        }
    }

    /// First and last time; `None` without times or if the points are not on this
    /// computer yet.
    pub fn span(&self) -> Option<(i64, i64)> {
        let (first, last) = (self.timed.first()?, self.timed.last()?);
        Some((first.0, last.0))
    }

    /// First and last time of each part without a pause of more than a day: one point
    /// with a time that is years off does not make the tour take those years.
    pub fn stretches(&self) -> impl Iterator<Item = (i64, i64)> {
        let is_one = |a: &(i64, f64, f64), b: &(i64, f64, f64)| b.0.saturating_sub(a.0) <= PAUSE_MS;
        let stretches = self.timed.chunk_by(is_one);
        stretches.filter_map(|points| Some((points.first()?.0, points.last()?.0)))
    }

    /// Where the tour was at that time: before the begin at its first point with a
    /// time, after the end at the last.
    pub fn position_at(&self, time_ms: i64) -> Option<(f64, f64)> {
        let next = self.timed.partition_point(|point| point.0 < time_ms);
        let before = next
            .checked_sub(1)
            .and_then(|before| self.timed.get(before));
        let (from, to) = match (before, self.timed.get(next)) {
            (Some(from), Some(to)) => (from, to),
            (from, to) => {
                let end = from.or(to)?;
                return Some((end.1, end.2));
            }
        };
        let part = (time_ms as f64 - from.0 as f64) / (to.0 as f64 - from.0 as f64);
        Some((
            from.1 + (to.1 - from.1) * part,
            from.2 + (to.2 - from.2) * part,
        ))
    }

    /// Index of the section; a time before the begin gives the first one that has
    /// times.
    pub fn section_at(&self, time_ms: i64) -> Option<usize> {
        let first = || self.ranges.first().map(|(id, _, _)| *id);
        let section = section_for_time(&self.ranges, time_ms).or_else(first)?;
        self.ids.iter().position(|id| *id == section)
    }

    /// Whether some part of the line, not only a point, is within `metres`, which
    /// are to be some kilometres at most.
    pub fn is_near(&self, lat: f64, lon: f64, metres: f64) -> bool {
        // In a plane around the place. A line across 180 degrees of longitude is not known
        // as one: it would go around the world.
        let per_lon = M_PER_DEG * lat.to_radians().cos();
        let flat = |point: (f64, f64)| ((point.1 - lon) * per_lon, (point.0 - lat) * M_PER_DEG);
        self.pieces.iter().any(|piece| {
            let (least, most) = (flat(piece.least), flat(piece.most));
            // From the place to the box; 0 in it.
            let east = least.0.max(-most.0).max(0.0);
            let north = least.1.max(-most.1).max(0.0);
            east.hypot(north) <= metres
                && (piece.points.windows(2))
                    .any(|ends| to_line(flat(ends[0]), flat(ends[1])) <= metres)
        })
    }
}
