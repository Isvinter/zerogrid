//! The page "Die Strecke" of a tour.

use std::ffi::OsStr;
use std::path::Path;

use super::fonts::clean;
use super::pages::{CAPTION_GAP, Cut, HEADING_HEIGHT, Item, What, cut_from, item, rect, text};
use crate::book::Route;
use crate::picture::Crop;
use crate::templates::Rect;

/// The place of a track, or of a map with the track on it.
pub(super) const MAP: Rect = rect(24.0, 24.0, 250.0, 146.0);
/// Room around a track for the marks at its ends.
pub(super) const MARK: f32 = 3.0;
/// Points of a track nearer than this to the last one say nothing in print.
const TRACK_STEP: f32 = 0.1;
/// The top of the heading, and of the first row; how high each row is, and
/// where its text stands in it. A rule ends it.
pub(super) const HEADING_TOP: f32 = 22.0;
pub(super) const ROWS_TOP: f32 = 44.0;
pub(super) const ROW: f32 = 11.3;
pub(super) const IN_ROW: f32 = 2.4;
pub(super) const ROW_TEXT: f32 = 6.5;
pub(super) const RULE: f32 = 0.2;
const PROFILE: Rect = rect(317.0, 120.0, 257.0, 50.0);
/// The least difference of height a profile is as high as, in metres: a way
/// along a lake must not look like the Alps.
const PROFILE_LEAST_M: f32 = 50.0;

pub(super) fn route_items(route: &Route, several: bool, cuts: &mut Vec<Cut>) -> Vec<Item> {
    let mut items = Vec::from_iter(track(&route.line, MAP));
    if let Some(map) = route.map.as_ref().filter(|map| is_plain_name(map)) {
        let file = cut_from(map.clone(), Crop::default(), MAP, None, cuts);
        let credit = clean(route.credit.as_deref().unwrap_or_default(), false);
        items.push(item(MAP, What::Map { file, credit }));
    }
    let left = PROFILE.x;
    let heading = rect(left, HEADING_TOP, PROFILE.w, HEADING_HEIGHT);
    items.push(text("heading", heading, "Die Strecke"));
    if several {
        items.push(text("name", rect(left, 34.0, PROFILE.w, 7.0), &route.name));
    }
    let mut y = ROWS_TOP;
    for (label, value) in &route.rows {
        items.push(text("name", rect(left, y + IN_ROW, 75.0, ROW_TEXT), label));
        items.push(text(
            "value",
            rect(left + 75.0, y + IN_ROW, 75.0, ROW_TEXT),
            value,
        ));
        y += ROW;
        items.push(item(rect(left, y, 150.0, RULE), What::Rule));
    }
    if let Some(points) = profile(&route.profile) {
        items.push(item(PROFILE, What::Profile { points }));
        let below = rect(left, PROFILE.y + PROFILE.h + CAPTION_GAP, PROFILE.w, 8.0);
        let told = "Höhenprofil vom Start bis zum Ziel";
        items.push(text("caption", below, told));
    }
    items
}

/// A track with the marks at its ends; `None` if it has no point.
pub(super) fn track(line: &[Vec<[f64; 2]>], place: Rect) -> Option<Item> {
    let sections = way(line, &place);
    let start = *sections.first()?.first()?;
    let goal = *sections.last()?.last()?;
    let track = What::Track {
        sections,
        start,
        goal,
    };
    Some(item(place, track))
}

/// Whether it is the name of a file and no path, which could lead out of the
/// folder of the book.
pub(crate) fn is_plain_name(name: &str) -> bool {
    Path::new(name).file_name() == Some(OsStr::new(name))
}

/// The line of a track in millimetres from the corner of `room`: as large as
/// it fits, in the middle, north up, and with its angles as they are.
pub(crate) fn way(line: &[Vec<[f64; 2]>], room: &Rect) -> Vec<Vec<[f32; 2]>> {
    let points = || line.iter().flatten().copied();
    let Some([origin, _]) = points().next() else {
        return Vec::new();
    };
    // Along the shorter way round the world.
    let lon = |lon: f64| (lon - origin + 540.0).rem_euclid(360.0) - 180.0;
    let bounds = |values: &mut dyn Iterator<Item = f64>| {
        values.fold((f64::MAX, f64::MIN), |(low, high), v| {
            (low.min(v), high.max(v))
        })
    };
    let (west, east) = bounds(&mut points().map(|p| lon(p[0])));
    let (south, north) = bounds(&mut points().map(|p| p[1]));
    let narrow = ((south + north) / 2.0).to_radians().cos().max(0.01);
    let (w, h) = (f64::from(room.w), f64::from(room.h));
    let inner = |side: f64| side - 2.0 * f64::from(MARK);
    let scale = (inner(w) / ((east - west) * narrow))
        .min(inner(h) / (north - south))
        // A track of one place has no size.
        .min(1e9);
    let place = |[x, y]: [f64; 2]| {
        let right = (lon(x) - (west + east) / 2.0) * narrow * scale;
        let up = (y - (south + north) / 2.0) * scale;
        [(w / 2.0 + right) as f32, (h / 2.0 - up) as f32]
    };
    line.iter()
        .filter(|section| !section.is_empty())
        .map(|section| thinned(section.iter().map(|p| place(*p))))
        .collect()
}

/// Without points that lie almost on the one before; the last one stays.
fn thinned(points: impl Iterator<Item = [f32; 2]>) -> Vec<[f32; 2]> {
    let mut kept: Vec<[f32; 2]> = Vec::new();
    let mut skipped = None;
    for point in points {
        let near = kept
            .last()
            .is_some_and(|k| (k[0] - point[0]).hypot(k[1] - point[1]) < TRACK_STEP);
        if near {
            skipped = Some(point);
        } else {
            kept.push(point);
            skipped = None;
        }
    }
    if let Some(last) = skipped {
        if kept.len() > 1 {
            kept.pop();
        }
        kept.push(last);
    }
    kept
}

/// A height profile in millimetres from the corner of its place; `None` if
/// there is none to show.
fn profile(profile: &[[f32; 2]]) -> Option<Vec<[f32; 2]>> {
    let known = |p: &&[f32; 2]| p.iter().all(|v| v.is_finite());
    let points: Vec<[f32; 2]> = profile.iter().filter(known).copied().collect();
    let ([start, _], [end, _]) = (*points.first()?, *points.last()?);
    let length = end - start;
    if length <= 0.0 {
        return None;
    }
    let low = points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let high = points.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    let range = (high - low).max(PROFILE_LEAST_M);
    let place = |[along, height]: [f32; 2]| {
        [
            (along - start) / length * PROFILE.w,
            // A little ground below the lowest point.
            PROFILE.h * (1.0 - 0.95 * (height - low) / range - 0.05),
        ]
    };
    Some(points.into_iter().map(place).collect())
}
