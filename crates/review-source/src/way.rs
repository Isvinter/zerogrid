//! Where and when a recording went, by the clocks on the spot, and what was taken on it.

use core_app::{App, AppError, TourPath};
use core_book::review::{LinePoint, PhotoFrom, thinned};
use core_book::{LocalTime, offset_of};
use core_track::Track;
use core_track::geo::haversine_m;
use uuid::Uuid;

use crate::folders::Folders;

const MINUTE_MS: i64 = 60_000;
/// How long before the begin or after the end a photo was taken at most, if it does
/// not say where.
const UNPLACED_MS: i64 = 15 * MINUTE_MS;
/// The same for one near the line. It covers countries where the clock differs by an
/// hour.
pub const PLACED_MS: i64 = 90 * MINUTE_MS;
/// How far from the line that is at most.
pub const NEAR_M: f64 = 1200.0;

/// How long before or after a recording one was taken that somebody put on it, at most.
/// It covers clocks of other countries, but not another day.
const OWN_MS: i64 = 12 * 60 * MINUTE_MS;
pub const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// How far from the line that is at most; else its place is wrong.
const OWN_M: f64 = 20_000.0;

/// Without `Debug`: it is private.
pub struct Way {
    path: TourPath,
    /// How far the clocks were ahead of UTC, in minutes.
    pub offset_min: i32,
    /// Begin and end of each part without a pause of more than a day. Empty if no time
    /// of day is known.
    pub spans: Vec<(LocalTime, LocalTime)>,
    /// For the review; whether a photo is near it, the path knows.
    pub line: Vec<LinePoint>,
    /// Else it is as if its points were not on this computer.
    pub is_readable: bool,
}

/// A way that photos can have been taken on.
pub struct OnWay {
    pub from: PhotoFrom,
    /// Begin and end with all pauses; from midnight to midnight if only the day is
    /// known.
    pub whole: (LocalTime, LocalTime),
    pub way: Way,
}

impl Way {
    /// `stored`: begin and end in UTC, which hold if no points with times are on this
    /// computer. `offsets` are what its own photos say, in the order of time.
    pub fn read(
        app: &App,
        id: Uuid,
        stored: Option<(i64, i64)>,
        mut offsets: Vec<(LocalTime, i32)>,
        folders: &Folders,
        zone: &dyn Fn(i64) -> i32,
    ) -> Way {
        let points = points_of(app, id);
        let is_readable = points.is_ok();
        let (path, track) = points.unwrap_or_default();
        let recorded = stretches(&path);
        let whole = recorded.first().zip(recorded.last());
        let whole = whole.map(|(first, last)| (first.0, last.1));
        // One of another day, or of a clock set wrongly, says nothing of this way.
        if let Some(times) = whole.or(stored) {
            offsets.retain(|clock| is_clock_of(*clock, times));
        }
        if offsets.is_empty()
            && let Some(whole) = whole
        {
            offsets.extend(folders.clock_on(&path, whole));
        }
        let offset_min = match (whole, offsets.first(), stored) {
            // Of its real begin, not of the first time a wrong clock gave.
            (Some((begin, _)), _, _) => offset_of(&track, &offsets, &|_| zone(begin)),
            (None, Some((_, offset)), _) => *offset,
            (None, None, Some((begin, _))) => zone(begin),
            (None, None, None) => 0,
        };
        let points = track.segments.iter().flat_map(|segment| &segment.points);
        let known = |ms: &i64| whole.is_some_and(|(begin, end)| (begin..=end).contains(ms));
        let line = points.map(|point| LinePoint {
            at: [point.lat, point.lon],
            ele: point.ele.map(|ele| ele as f32),
            time: (point.time_ms.filter(known)).map(|ms| LocalTime::from_utc(ms, offset_min)),
        });
        let mut way = Way {
            offset_min,
            spans: Vec::new(),
            line: thinned(line.collect()),
            is_readable,
            path,
        };
        let spans = if recorded.is_empty() {
            stored.into_iter().collect()
        } else {
            recorded
        };
        way.spans = spans.into_iter().map(|times| way.local(times)).collect();
        way
    }

    /// Two UTC times as the clocks there showed them.
    pub fn local(&self, (begin, end): (i64, i64)) -> (LocalTime, LocalTime) {
        let local = |ms| LocalTime::from_utc(ms, self.offset_min);
        (local(begin), local(end))
    }

    /// How far a photo is from it in time, and how long the part is it would be of;
    /// `None` if it was not taken on it.
    fn distance(&self, taken: LocalTime, place: Option<[f64; 2]>) -> Option<(i64, i64)> {
        // Without a line there is nothing its place could be compared with.
        let place = place.filter(|_| self.path.span().is_some());
        let most = match place {
            Some(_) => PLACED_MS,
            None => UNPLACED_MS,
        };
        let away = self.spans.iter().map(|(begin, end)| {
            let before = begin.0.saturating_sub(taken.0);
            let after = taken.0.saturating_sub(end.0);
            (before.max(after).max(0), end.0.saturating_sub(begin.0))
        });
        let nearest = away.min().filter(|(away, _)| *away <= most)?;
        let utc = (taken.0).saturating_sub(i64::from(self.offset_min) * MINUTE_MS);
        let is_near = |[lat, lon]: [f64; 2]| {
            let was_there = |ms: i64| {
                let then = self.path.position_at(ms);
                then.is_some_and(|then| haversine_m(lat, lon, then.0, then.1) <= NEAR_M)
            };
            // The ends of a round are at home, where others take photos meanwhile. Elsewhere
            // a clock may be wrong.
            let at_an_end = was_there(i64::MIN) || was_there(i64::MAX);
            let around = [-UNPLACED_MS, 0, UNPLACED_MS];
            let in_time = || around.iter().any(|by| was_there(utc.saturating_add(*by)));
            self.path.is_near(lat, lon, NEAR_M) && (!at_an_end || in_time())
        };
        place.is_none_or(is_near).then_some(nearest)
    }
}

impl OnWay {
    /// Whether one that somebody put on it can be of it.
    pub fn may_have(&self, taken: LocalTime) -> bool {
        let (begin, end) = self.whole;
        (begin.0.saturating_sub(OWN_MS)..=end.0.saturating_add(OWN_MS)).contains(&taken.0)
    }

    /// The same if only its day is known, as midnight: that may be the next one too.
    pub fn may_have_day(&self, day: LocalTime) -> bool {
        let (begin, end) = self.whole;
        // The midnight a day ends at is not of the next one.
        let last = LocalTime(end.0.saturating_sub(1).max(begin.0));
        let first = midnight(begin).0.saturating_sub(DAY_MS);
        (first..=midnight(last).0.saturating_add(DAY_MS)).contains(&day.0)
    }

    /// Whether one of it can have been taken there. Without a line nobody knows.
    pub fn may_be_at(&self, [lat, lon]: [f64; 2]) -> bool {
        self.way.path.span().is_none() || self.way.path.is_near(lat, lon, OWN_M)
    }
}

/// Without times, or if they are not on this computer, its points are no use.
fn points_of(app: &App, id: Uuid) -> Result<(TourPath, Track), AppError> {
    let path = app.tour_path(id)?;
    let track = match path.span() {
        Some(_) => app.track_points(id)?,
        None => Track::default(),
    };
    Ok((path, track))
}

/// Midnight of the day of `time`.
pub fn midnight(time: LocalTime) -> LocalTime {
    LocalTime(time.0 - time.0.rem_euclid(DAY_MS))
}

/// Whether a photo with this time and offset was taken about between two UTC times.
pub fn is_clock_of((taken, offset_min): (LocalTime, i32), (begin, end): (i64, i64)) -> bool {
    let utc = taken.0.saturating_sub(i64::from(offset_min) * MINUTE_MS);
    (begin.saturating_sub(PLACED_MS)..=end.saturating_add(PLACED_MS)).contains(&utc)
}

/// One point with a time that is years off is no part of the way, or it would last for
/// those years.
fn stretches(path: &TourPath) -> Vec<(i64, i64)> {
    let all: Vec<_> = path.stretches().collect();
    let longer = all.iter().copied().filter(|(begin, end)| begin < end);
    let longer: Vec<_> = longer.collect();
    if longer.is_empty() { all } else { longer }
}

/// What a photo with a time of day was taken on: the nearest in time. Of several it is
/// the shortest, as of a flight within a tour.
pub fn taken_on(ways: &[OnWay], taken: LocalTime, place: Option<[f64; 2]>) -> PhotoFrom {
    let id = |from| match from {
        PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => id,
        PhotoFrom::LeftOut | PhotoFrom::None => Uuid::nil(),
    };
    let near = ways.iter().filter_map(|OnWay { from, way, .. }| {
        let (away, length) = way.distance(taken, place)?;
        Some((away, length, id(*from), *from))
    });
    let nearest = near.min_by_key(|(away, length, id, _)| (*away, *length, *id));
    nearest.map_or(PhotoFrom::None, |(_, _, _, from)| from)
}
