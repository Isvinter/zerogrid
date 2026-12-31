//! What a map of a year shows: lines of recordings, and dots for days without one.

use std::collections::{BTreeMap, HashMap};

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::covered::unrecorded_days;
use super::home::{home, is_away, metres};
use super::net::{NET_M, View, WORLD, beside, crosses, project, rounded, within};
use super::numbers::days_of;
use super::{
    ChapterKind, LinePoint, Outline, OutlineDay, PhotoFrom, ReviewInput, ReviewKind, ReviewPhoto,
    Standing,
};
use crate::templates::Rect;

/// Of a day without a recording.
pub(super) const DOT: [u8; 3] = [0xe0, 0x8a, 0x00];
/// A line goes by the crossings it comes so near to and only once it is so far from the one
/// before, else it would jump to and fro where it runs between two rows of them.
const NEAR_M: f64 = NET_M / 2.0;
const ONWARDS_M: f64 = 0.75 * NET_M;
/// But where its points are further apart, none is left out.
const FAR_M: f64 = 1.5 * NET_M;

/// Home is known to about a kilometre and a half, and a spot to half of one.
const AT_HOME_M: f64 = 2_000.0;

/// A line or a dot, in metres of the net. A line over 180 degrees goes on beyond the edge
/// of the world, so that it stays in one piece.
pub(super) struct Mark {
    pub(super) ink: [u8; 3],
    pub(super) days: Vec<Date>,
    /// One for a dot, at least two for a line.
    pub(super) points: Vec<[f64; 2]>,
    pub(super) is_dot: bool,
}

impl Mark {
    /// What of it is on a view or nearer than `free` mm to its edge: a dot as a single
    /// point, a line in one piece or several.
    pub(super) fn drawn(&self, view: &View, room: &Rect, free: f32) -> Vec<Vec<[f32; 2]>> {
        let xs = self.points.iter().map(|at| at[0]);
        let (low, high) = xs.fold((f64::MAX, f64::MIN), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        let middle = (low + high) / 2.0;
        let by = beside(middle, view.middle[0]) - middle;
        // One around half the world is also seen from its other end.
        let turns: &[f64] = match high - low > WORLD / 4.0 {
            true => &[-WORLD, 0.0, WORLD],
            false => &[0.0],
        };
        let mut pieces: Vec<Vec<[f32; 2]>> = Vec::new();
        for turn in turns {
            let place = |[x, y]: &[f64; 2]| view.place([x + by + turn, *y]);
            if self.is_dot {
                let at = place(&self.points[0]);
                pieces.extend(within(at, room, free).then(|| vec![at]));
                continue;
            }
            let mut goes_on = false;
            for ends in self.points.windows(2) {
                let [from, to] = [place(&ends[0]), place(&ends[1])];
                let is_seen = crosses([from, to], room, free);
                match pieces.last_mut().filter(|_| is_seen && goes_on) {
                    Some(piece) => piece.push(to),
                    None if is_seen => pieces.push(vec![from, to]),
                    None => {}
                }
                goes_on = is_seen;
            }
        }
        pieces
    }

    /// Whether it is more than a dot or a spot.
    pub(super) fn is_way(&self) -> bool {
        self.points.iter().any(|at| *at != self.points[0])
    }

    pub(super) fn is_on(&self, view: &View, room: &Rect) -> bool {
        !self.drawn(view, room, 0.0).is_empty()
    }
}

/// What a line of a sport is drawn with.
pub(super) fn ink_of(activity: Activity) -> [u8; 3] {
    match activity {
        Activity::Bike | Activity::Mtb => [0xc8, 0x20, 0x2b],
        Activity::SkiTour => [0x1f, 0x4a, 0xa8],
        Activity::Hike => [0x2e, 0x7d, 0x32],
        Activity::Longboard => [0x7a, 0x3f, 0xa0],
        Activity::Flight => [0x0f, 0x8a, 0x8a],
        Activity::Other => [0x55, 0x55, 0x55],
    }
}

/// Tours in the order of time, then flights, then dots. In a book for the family only the
/// days of its journeys, as dots. What is ticked does not matter here.
pub(super) fn marks(kind: ReviewKind, input: &ReviewInput, outline: &Outline) -> Vec<Mark> {
    let home = home(input);
    let known = input.photos.iter().map(|photo| (photo.offer.id, photo));
    let known: HashMap<Uuid, &ReviewPhoto> = known.collect();
    let places = |days: &[&OutlineDay], only_free: bool| -> Vec<[f64; 2]> {
        let photos = days.iter().flat_map(|day| &day.photos);
        let photos = photos.filter_map(|id| known.get(id));
        let photos = photos.filter(|photo| !only_free || photo.from == PhotoFrom::None);
        let places = photos.filter_map(|photo| photo.place);
        places.filter(|place| is_away(home, *place)).collect()
    };
    let mut marks = Vec::new();
    if kind == ReviewKind::Family {
        let journeys = outline.chapters.iter();
        // Also those without pages of their own: they were there all the same.
        let journeys = journeys.filter(|chapter| chapter.kind == ChapterKind::Journey);
        let days = journeys.flat_map(|chapter| &chapter.days);
        marks.extend(days.filter_map(|day| dot(day.date, &places(&[day], false), home)));
        return marks;
    }
    for tour in &input.tours {
        if tour.standing != Standing::LeftOut {
            let days = days_of(tour).into_iter().collect();
            marks.extend(line(ink_of(tour.activity), days, &tour.line, home));
        }
    }
    for flight in &input.flights {
        let days = vec![flight.start.date()];
        marks.extend(line(ink_of(Activity::Flight), days, &flight.line, home));
    }
    let mut by_date: BTreeMap<Date, Vec<&OutlineDay>> = BTreeMap::new();
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    for day in days.chain(&outline.loose) {
        by_date.entry(day.date).or_default().push(day);
    }
    for date in unrecorded_days(outline, input) {
        let mut days = by_date.remove(&date).unwrap_or_default();
        if days.iter().any(|day| day.what.is_guessed()) {
            days.retain(|day| day.what.is_guessed());
        }
        marks.extend(dot(date, &places(&days, true), home));
    }
    marks
}

/// In the middle of the photos of a day, so that a few on the way there move it little.
/// `places` are all away from home, and so is the dot.
fn dot(date: Date, places: &[[f64; 2]], home: Option<[f64; 2]>) -> Option<Mark> {
    let mut at = middle(places)?;
    if !is_away(home, at) {
        // They lie around home: the nearest of them.
        let away = |place: &&[f64; 2]| metres(at, **place);
        at = *places.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
    }
    Some(Mark {
        ink: DOT,
        days: vec![date],
        points: vec![project(rounded(at)?)],
        is_dot: true,
    })
}

/// The median of latitude and longitude.
fn middle(places: &[[f64; 2]]) -> Option<[f64; 2]> {
    let places = || places.iter().filter(|at| at.iter().all(|v| v.is_finite()));
    let [_, first] = *places().next()?;
    // Along the shorter way round the world.
    let lon = |lon: f64| first + (lon - first + 540.0).rem_euclid(360.0) - 180.0;
    let median = |values: &mut dyn Iterator<Item = f64>| {
        let mut values: Vec<f64> = values.collect();
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let lat = median(&mut places().map(|at| at[0]));
    let lon = median(&mut places().map(|at| lon(at[1])));
    Some([lat, lon])
}

/// A recording on the 500 m net; `None` without a place, or if it is a spot at home, which
/// would be marked by it.
fn line(ink: [u8; 3], days: Vec<Date>, line: &[LinePoint], home: Option<[f64; 2]>) -> Option<Mark> {
    let places = line
        .iter()
        .filter_map(|point| Some((point.at, rounded(point.at)?)));
    let places: Vec<_> = places.collect();
    let mut kept: Vec<[f64; 2]> = Vec::new();
    for (number, (at, crossing)) in places.iter().enumerate() {
        let away = |from: &[f64; 2]| metres(*from, *at);
        let is_end = number == 0 || number + 1 == places.len();
        let goes_by = is_end
            || kept.last().is_some_and(|last| {
                let from_last = away(last);
                from_last > FAR_M || (from_last > ONWARDS_M && away(crossing) <= NEAR_M)
            });
        if goes_by && kept.last() != Some(crossing) {
            kept.push(*crossing);
        }
    }
    if is_spot(&kept) && home.is_some_and(|home| metres(home, kept[0]) < AT_HOME_M) {
        return None;
    }
    let mut points: Vec<[f64; 2]> = Vec::new();
    for at in kept {
        let [x, y] = project(at);
        let x = points.last().map_or(x, |last| beside(x, last[0]));
        points.push([x, y]);
    }
    if let [only] = points[..] {
        // A flight down a small hill is still to be seen.
        points.push(only);
    }
    (!points.is_empty()).then_some(Mark {
        ink,
        days,
        points,
        is_dot: false,
    })
}

/// Whether crossings are all within a mesh of the net, which is a millimetre on a map.
fn is_spot(crossings: &[[f64; 2]]) -> bool {
    let is_near = |from: &[f64; 2]| crossings.iter().all(|at| metres(*from, *at) < FAR_M);
    !crossings.is_empty() && crossings.iter().all(is_near)
}

#[cfg(test)]
mod tests;
