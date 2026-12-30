//! Where a tour went and when, to tell what was taken on it.

#[cfg(test)]
mod tests;

use core_storage::MediaKind;
use core_track::Track;
use core_track::geo::EARTH_RADIUS_M;
use uuid::Uuid;

use crate::photos::position_at;
use crate::tour_import::{section_for_time, section_ranges};
use crate::{App, AppError};

const M_PER_DEG: f64 = EARTH_RADIUS_M * std::f64::consts::PI / 180.0;

/// How many lines share a box.
const LINES: usize = 64;

/// The track of a tour, loaded once for many questions. Without `Debug`: where
/// somebody was is private.
pub struct TourPath {
    track: Track,
    /// Of its sections, in their order.
    ids: Vec<Uuid>,
    /// Of the sections with times.
    ranges: Vec<(Uuid, i64, i64)>,
    span: Option<(i64, i64)>,
    pieces: Vec<Piece>,
    photos: Vec<Uuid>,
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
        let (track, ids, media) = {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            storage.track(id)?;
            let track = match crate::sync::points_not_here(storage, id)? {
                true => Track::default(),
                false => storage.load_track(id)?,
            };
            (track, storage.segment_ids(id)?, storage.list_media(id)?)
        };
        let photos = media.iter().filter(|m| m.kind == MediaKind::Photo);
        Ok(TourPath::new(track, ids, photos.map(|m| m.id).collect()))
    }
}

impl TourPath {
    fn new(track: Track, ids: Vec<Uuid>, photos: Vec<Uuid>) -> Self {
        let points = || track.segments.iter().flat_map(|segment| &segment.points);
        let times = || points().filter_map(|point| point.time_ms);
        TourPath {
            ranges: section_ranges(&track, &ids),
            span: times().min().zip(times().max()),
            pieces: pieces_of(&track),
            track,
            ids,
            photos,
        }
    }

    /// First and last time; `None` without times or if the points are not on this
    /// computer yet.
    pub fn span(&self) -> Option<(i64, i64)> {
        self.span
    }

    /// Where the tour was at that time: before the begin at its first point with a
    /// time, after the end at the last.
    pub fn position_at(&self, time_ms: i64) -> Option<(f64, f64)> {
        let (begin, end) = self.span?;
        position_at(&self.track, time_ms.clamp(begin, end))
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
        // In a plane around the place.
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

    /// The photos of the tour itself.
    pub fn photos(&self) -> &[Uuid] {
        &self.photos
    }
}
